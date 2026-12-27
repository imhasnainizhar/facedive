//! Passwords, keys, card and identity numbers, as far as their form gives them away (BR-MEM-06).

/// Fewer digits than any card, phone or identity number has.
const LONG_NUMBER: usize = 9;
/// With a letter in it: the number of a passport, not of a room.
const LETTERED_NUMBER: usize = 6;
const LONG_KEY: usize = 20;

const PASSWORDS: [&str; 5] = ["password", "passwort", "passcode", "passphrase", "pwd"];
/// Their value always has a digit, so "the PIN is at the front desk" names none.
const NUMBERS: [&str; 4] = ["pin", "passport", "ssn", "iban"];
const LINKS: [&str; 4] = [":", "=", "is", "ist"];
const FILLERS: [&str; 6] = ["number", "no", "nr", "nummer", "code", ""];
const FOR: [&str; 4] = ["for", "of", "für", "to"];
/// "The password for the office Wi-Fi is ...": so far a comma does not end what it is for, further on it does.
const LONGEST_FOR: usize = 5;

pub(super) fn holds_a_secret(text: &str) -> bool {
    let text = without_dates(text);

    names_a_secret(&text)
        || text
            .split(|c: char| !(c.is_numeric() || c.is_whitespace() || matches!(c, '-' | '–' | '.' | '/')))
            .any(|group| digits(group) >= LONG_NUMBER)
        || text
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| digits(word) >= LETTERED_NUMBER && has_letters(word))
        || text
            .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+' | '/' | '=')))
            .any(|word| word.len() >= LONG_KEY && digits(word) > 0 && has_letters(word))
}

/// "Password" alone is a word like any other. It names a secret only with a value behind it.
fn names_a_secret(text: &str) -> bool {
    let spaced = text.to_lowercase().replace(':', " : ").replace('=', " = ");
    let written: Vec<&str> = spaced.split_whitespace().collect();
    let words: Vec<&str> = written
        .iter()
        .map(|word| match *word {
            ":" | "=" => word,
            word => word.trim_matches(|c: char| !c.is_alphanumeric()),
        })
        .collect();

    words.iter().enumerate().any(|(place, word)| {
        // "Wi-Fi-password"
        let name = word.rsplit(['-', '/', '_']).next().unwrap_or(word);
        let is_password = PASSWORDS.contains(&name);
        if !is_password && !NUMBERS.contains(&name) {
            return false;
        }

        let mut rest = after(&words[place + 1..], &FILLERS);
        if rest.first().is_some_and(|word| FOR.contains(word)) {
            let start = words.len() - rest.len();
            let clause = written[start..]
                .iter()
                .take_while(|word| !word.ends_with(['.', '!', '?', ';', ',']));
            let reach = clause.count().max(LONGEST_FOR) + 1;
            let link = rest.iter().take(reach).position(|word| LINKS.contains(word));
            rest = link.map_or(&[], |link| &rest[link..]);
        }
        let value = after(rest, &LINKS);
        let linked = value.len() < rest.len();
        let Some(value) = value.first() else {
            return false;
        };

        match (is_password, linked) {
            (true, true) => true,
            (false, true) => digits(value) > 0,
            (_, false) => digits(value) >= 4 || (digits(value) > 0 && has_letters(value)),
        }
    })
}

fn after<'a, 'b>(words: &'a [&'b str], skipped: &[&str]) -> &'a [&'b str] {
    let start = words.iter().take_while(|word| skipped.contains(*word)).count();

    &words[start..]
}

/// With a comma for each date, so that "14.01.2026 - 16.01.2026" is not one long number.
fn without_dates(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut kept = String::with_capacity(text.len());
    let mut place = 0;

    while place < chars.len() {
        if let Some(length) = date_at(&chars, place) {
            kept.push(',');
            place += length;
        } else {
            kept.push(chars[place]);
            place += 1;
        }
    }

    kept
}

/// The length of the date in digits that starts here, in any usual order. A part of a longer row of groups, as in
/// "12-11-10-4567", is none.
fn date_at(chars: &[char], start: usize) -> Option<usize> {
    let digit = |place: usize| chars.get(place).is_some_and(char::is_ascii_digit);
    let group = |start: usize| {
        let written: String = chars[start..].iter().take_while(|c| c.is_ascii_digit()).collect();
        let number: u16 = written.parse().ok()?;
        Some((written.len(), number))
    };
    if !digit(start) || (start > 0 && digit(start - 1)) {
        return None;
    }

    let first = group(start)?;
    let separator = *chars
        .get(start + first.0)
        .filter(|c| matches!(c, '-' | '.' | '/' | ' '))?;
    let second_at = start + first.0 + 1;
    let second = group(second_at)?;
    let third_at = second_at + second.0 + 1;
    if chars.get(third_at - 1) != Some(&separator) {
        return None;
    }
    let third = group(third_at)?;
    let end = third_at + third.0;
    let goes_on = chars.get(end) == Some(&separator) && digit(end + 1);
    let went_on = start > 1 && chars[start - 1] == separator && digit(start - 2);

    let is_year = |(length, number)| length == 4 && (1900..=2100).contains(&number);
    let is_short_year = |(length, _)| length == 2 && separator != ' ';
    let is_day = |(length, number), most| length <= 2 && (1..=most).contains(&number);
    let is_day_and_month =
        |one, other| (is_day(one, 31) && is_day(other, 12)) || (is_day(one, 12) && is_day(other, 31));
    let is_date = (is_year(first) && is_day_and_month(second, third))
        || ((is_year(third) || is_short_year(third)) && is_day_and_month(first, second));

    (is_date && !goes_on && !went_on).then_some(end - start)
}

fn digits(text: &str) -> usize {
    text.chars().filter(|c| c.is_numeric()).count()
}

fn has_letters(text: &str) -> bool {
    text.chars().any(char::is_alphabetic)
}
