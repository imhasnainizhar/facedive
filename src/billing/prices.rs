//! The AI providers' list prices and the cost of one step (BR-PLN-11). A model that is not in the table has no
//! price, so the platform does not offer it. Nothing is worked out from a similar name.

use laravel::ai::Usage;

use crate::models::Provider;

const TOKENS_PER_PRICE: u128 = 1_000_000;

/// Micro-dollars for a million tokens.
#[derive(Clone, Copy)]
struct Rates {
    input: u64,
    cache_write: u64,
    cache_read: u64,
    output: u64,
}

const fn rates(input: u64, cache_write: u64, cache_read: u64, output: u64) -> Rates {
    Rates {
        input,
        cache_write,
        cache_read,
        output,
    }
}

struct Price {
    rates: Rates,
    /// The rates of a whole step whose prompt is longer than this many tokens, cached ones included.
    longer: Option<(u64, Rates)>,
}

const fn flat(input: u64, cache_write: u64, cache_read: u64, output: u64) -> Price {
    Price {
        rates: rates(input, cache_write, cache_read, output),
        longer: None,
    }
}

/// OpenAI's models of today all cost twice as much for the prompt and half as much again for the answer above 272,000
/// tokens.
const fn openai_rates(input: u64, cache_write: u64, cache_read: u64, output: u64) -> Price {
    Price {
        rates: rates(input, cache_write, cache_read, output),
        longer: Some((
            272_000,
            rates(input * 2, cache_write * 2, cache_read * 2, output / 2 * 3),
        )),
    }
}

/// What one step cost, in micro-dollars rounded down, or `None` for a model without a price. Ask it once per step and
/// never for a sum of steps: some prices depend on the length of the step's own prompt.
pub fn cost(provider: Provider, model: &str, usage: &Usage) -> Option<i64> {
    let price = price_of(provider, model)?;
    let rates = match price.longer {
        Some((limit, longer)) if usage.input_tokens > limit => longer,
        _ => price.rates,
    };

    let total: u128 = [
        (usage.uncached_input_tokens(), rates.input),
        (usage.cache_write_input_tokens.unwrap_or(0), rates.cache_write),
        (usage.cache_read_input_tokens.unwrap_or(0), rates.cache_read),
        (usage.output_tokens, rates.output),
    ]
    .into_iter()
    .map(|(tokens, rate)| u128::from(tokens) * u128::from(rate))
    .sum();

    Some(i64::try_from(total / TOKENS_PER_PRICE).unwrap_or(i64::MAX))
}

/// Whether the platform can offer this model.
pub fn has_price(provider: Provider, model: &str) -> bool {
    price_of(provider, model).is_some()
}

fn price_of(provider: Provider, model: &str) -> Option<Price> {
    match provider {
        Provider::Anthropic => anthropic(model),
        Provider::Openai => openai(model),
        Provider::Google | Provider::Local => None,
    }
}

/// Official: platform.claude.com/docs/en/about-claude/pricing, read on 2026-12-27. Cache writes are the 5-minute ones,
/// the only kind the framework asks for.
fn anthropic(model: &str) -> Option<Price> {
    Some(match model {
        "claude-fable-5-2" | "claude-mythos-5-2" => flat(8_000_000, 10_000_000, 200_000, 40_000_000),
        "claude-fable-5-1" | "claude-mythos-5-1" => flat(10_000_000, 12_500_000, 250_000, 50_000_000),
        "claude-fable-5" | "claude-mythos-5" => flat(10_000_000, 12_500_000, 1_000_000, 50_000_000),
        "claude-opus-5-6" | "claude-opus-5-5" => flat(4_000_000, 5_000_000, 200_000, 20_000_000),
        "claude-opus-5"
        | "claude-opus-4-8"
        | "claude-opus-4-7"
        | "claude-opus-4-6"
        | "claude-opus-4-5"
        | "claude-opus-4-5-20251101" => flat(5_000_000, 6_250_000, 500_000, 25_000_000),
        "claude-sonnet-5-6" | "claude-sonnet-5-5" => flat(2_000_000, 2_500_000, 100_000, 10_000_000),
        "claude-sonnet-5" => flat(2_000_000, 2_500_000, 200_000, 10_000_000),
        "claude-sonnet-4-6" => flat(3_000_000, 3_750_000, 300_000, 15_000_000),
        "claude-haiku-5-5" => Price {
            rates: rates(100_000, 125_000, 10_000, 500_000),
            longer: Some((100_000, rates(500_000, 625_000, 50_000, 2_500_000))),
        },
        "claude-haiku-4-5" | "claude-haiku-4-5-20251001" => flat(1_000_000, 1_250_000, 100_000, 5_000_000),
        _ => return None,
    })
}

/// NOT OFFICIAL, TO BE CHECKED BEFORE THE PLATFORM OPENS: OpenAI's own page could not be read, so these come from
/// LiteLLM's community list (github.com/BerriAI/litellm, model_prices_and_context_window.json), read on 2026-12-27.
/// Models for which that list has no cache write price are left out.
fn openai(model: &str) -> Option<Price> {
    Some(match model {
        "gpt-6.3-astra" | "gpt-6.2-astra" => openai_rates(8_000_000, 10_000_000, 400_000, 40_000_000),
        "gpt-6-astra" => openai_rates(10_000_000, 12_500_000, 1_000_000, 50_000_000),
        "gpt-6.2-sol" | "gpt-6.1-sol" => openai_rates(2_000_000, 2_500_000, 100_000, 10_000_000),
        "gpt-6-sol" => openai_rates(2_000_000, 2_500_000, 200_000, 10_000_000),
        "gpt-6.1-terra" => openai_rates(1_000_000, 1_250_000, 50_000, 5_000_000),
        "gpt-6-luna" => openai_rates(100_000, 125_000, 10_000, 500_000),
        "gpt-5.6-sol" => openai_rates(5_000_000, 6_250_000, 500_000, 30_000_000),
        "gpt-5.6-terra" => openai_rates(2_000_000, 2_500_000, 200_000, 12_000_000),
        "gpt-5.6-luna" => openai_rates(200_000, 250_000, 20_000, 1_200_000),
        _ => return None,
    })
}
