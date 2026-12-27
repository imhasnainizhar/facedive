use laravel::auth::{Auth, Passwords};
use laravel::config::Section;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::mail::{self, Mailable};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{Rule, ValidRequest, invalid};
use laravel::{cache, db, task};

use crate::config::facedive::{BRAND, Facedive, Mode};
use crate::connect::{self, grants};
use crate::http::handlers::pages;
use crate::models::User;

const SIGN_INS_A_MINUTE: i64 = 5;

/// Where the framework's `Authenticate` keeps the page a guest first asked for.
const INTENDED: &str = "url.intended";

/// Unique among the advisory locks taken in this database.
const FIRST_OWNER_LOCK: i64 = 0x0FAC_ED1E;

/// The sign-in counter's cache key, a 255-character column, contains an email.
const EMAIL_MAX: usize = 190;

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(
        required.message("Enter your email."),
        Rule::max_length(EMAIL_MAX).message("Use at most :max characters."),
        email.message("Enter a valid email address."),
    )]
    pub email: String,
    #[validate(required.message("Enter your password."))]
    pub password: Password,
    #[serde(default)]
    pub remember: bool,
}

#[laravel::input]
#[validate(anyone)]
pub struct Register {
    #[validate(required.message("Enter your name."), max_length(100).message("Use at most :max characters."))]
    pub name: String,
    #[transform(lowercase)]
    #[validate(
        required.message("Enter your email."),
        Rule::max_length(EMAIL_MAX).message("Use at most :max characters."),
        email.message("Enter a valid email address."),
    )]
    pub email: String,
    #[validate(
        required.message("Enter your password."),
        password(min = 10).message("Use at least 10 characters."),
    )]
    pub password: Password,
    pub timezone: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct ForgotPassword {
    #[transform(lowercase)]
    #[validate(required.message("Enter your email."), email.message("Enter a valid email address."))]
    pub email: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct ResetPassword {
    #[validate(required)]
    pub token: String,
    #[transform(lowercase)]
    #[validate(required.message("Enter your email."), email.message("Enter a valid email address."))]
    pub email: String,
    #[validate(
        required.message("Enter your password."),
        password(min = 10).message("Use at least 10 characters."),
    )]
    pub password: Password,
}

#[derive(Mailable)]
#[mail(subject = Self::subject, text = "mail.reset-link")]
pub struct ResetLink {
    pub url: String,
}

impl ResetLink {
    fn subject(&self) -> String {
        format!("Reset your {BRAND} password")
    }
}

#[laravel::auth::page(login)]
pub async fn show_login() -> Page {
    // Whatever ended the last session, the browser must not keep its pages for the next person's Back button.
    inertia::render("auth/Login", props! {}).clear_history()
}

pub async fn show_register(facedive: Section<Facedive>) -> laravel::Result<Page> {
    Ok(inertia::render(
        "auth/Register",
        props! { signupOpen => signup_open(&facedive).await? },
    ))
}

pub async fn show_forgot() -> Page {
    inertia::render("auth/Forgot", props! {})
}

pub async fn show_reset() -> Page {
    inertia::render("auth/Reset", props! {})
}

pub async fn login(auth: Auth<User>, form: ValidRequest<Login>) -> laravel::Result<Redirect> {
    // A fixed minute, not the framework's throttle: that one hands an attempt back every 12 seconds, and
    // BH-ACC-10 refuses for the rest of the minute. Counted before the check, so parallel guesses can't slip by.
    let attempts = format!("login:{}|{}", form.email, form.request().ip_network());
    if cache::increment_or_add(&attempts, 1, 1.minute()).await? > SIGN_INS_A_MINUTE {
        invalid!(email => "Too many sign-in attempts. Try again in a minute.");
    }

    let Some(user) = auth.validate(&form.email, &form.password).await? else {
        invalid!(email => "Email or password is incorrect");
    };

    cache::forget(&attempts).await?;
    auth.login(&user).remember(form.remember).await?;
    inertia::clear_history()?;

    forget_foreign_intended(form.request())?;
    Ok(Redirect::intended(pages::calendar, ()))
}

pub async fn register(
    auth: Auth<User>,
    facedive: Section<Facedive>,
    form: ValidRequest<Register>,
) -> laravel::Result<Redirect> {
    let timezone = form
        .timezone
        .as_deref()
        .and_then(User::known_timezone)
        .unwrap_or_else(|| "UTC".to_owned());

    let signed_up = db::transaction(async |tx| {
        // Two first sign-ups at once: the second waits here, then finds the owner and is refused (BR-ACC-07).
        if facedive.mode == Mode::SelfHost {
            db::query!(tx, "SELECT pg_advisory_xact_lock({FIRST_OWNER_LOCK})")
                .statement()
                .await?;
        }

        if !signup_open(&facedive).await? {
            invalid!(email => "Sign-up is closed on this installation.");
        }

        create!(User {
            name: &form.name,
            email: &form.email,
            password: &form.password,
            timezone,
        })
        .await
    })
    .await;

    let user = match signed_up {
        Err(error) if db::is_unique_violation(&error) => {
            invalid!(email => "This email already has an account.");
        }
        signed_up => signed_up?,
    };

    auth.login(&user).await?;
    inertia::clear_history()?;

    forget_foreign_intended(form.request())?;
    Ok(Redirect::intended(pages::calendar, ()))
}

pub async fn logout(auth: Auth<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;
    inertia::clear_history()?;

    Ok(Redirect::to("/"))
}

pub async fn forgot_password(
    passwords: Passwords<User>,
    Valid(form): Valid<ForgotPassword>,
) -> laravel::Result<Redirect> {
    // In the background, so neither the time taken nor a mail failure says whether the email has an account.
    task::background(async move {
        passwords
            .send_reset_link_with(&form.email, async |user, token| {
                // The framework encodes the query; behind `#` it never reaches a server, so no log can hold the token.
                let link = route!(show_reset, token = &token, email = &form.email)?.replacen('?', "#", 1);
                // Not the request's own host, which a stranger can choose.
                let url = connect::url(path_of(&link));

                mail::to(&user).queue(ResetLink { url }).await
            })
            .await
    })?;

    Ok(Redirect::back().with(
        "status",
        "If that email has an account, we've sent it a link to reset the password.",
    ))
}

pub async fn reset_password(
    auth: Auth<User>,
    passwords: Passwords<User>,
    Valid(form): Valid<ResetPassword>,
) -> laravel::Result<Redirect> {
    let signed_in = auth.user().await?;
    // One transaction: a password never changes while an app stays connected under the old one (BR-CON-12).
    let user = db::transaction(async |_| {
        if let Some(user) = passwords.validate(&form.email, &form.token).await? {
            grants::end_all(&user).await?;
        }

        passwords.reset(&form.email, &form.token, &form.password).await
    })
    .await?;

    // The reset ends this session too. Ending it here leaves one that can carry the message to the next page.
    if signed_in.is_some_and(|signed_in| signed_in.id == user.id) {
        auth.logout().await?;
        inertia::clear_history()?;
    }

    Ok(redirect!(show_login).with("status", "Your password has been changed. Sign in with the new one."))
}

/// A generated address without its scheme and host.
fn path_of(url: &str) -> &str {
    let after_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);

    after_scheme.find('/').map_or("/", |start| &after_scheme[start..])
}

/// Platform sign-up is always open. Self-host lets the first person in, then only when whoever runs it opens it
/// (BR-ACC-07).
async fn signup_open(facedive: &Facedive) -> laravel::Result<bool> {
    Ok(facedive.mode == Mode::Platform || facedive.open_signup || !User::query().exists().await?)
}

fn forget_foreign_intended(request: &Request) -> laravel::Result<()> {
    let session = request.session()?;
    let foreign = session.get::<String>(INTENDED).is_some_and(|url| {
        !url.strip_prefix(&request.origin())
            .is_some_and(|rest| rest.starts_with('/'))
    });

    if foreign {
        session.forget(INTENDED);
    }

    Ok(())
}
