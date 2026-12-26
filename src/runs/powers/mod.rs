//! One adapter per provider, and what they share: `http` for the calls, `work` for the words.

pub mod claude;
pub mod http;
pub mod openai;
pub mod routine;
pub mod work;
