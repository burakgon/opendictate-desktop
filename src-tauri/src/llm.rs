//! One way to ask a language model, whatever answers: an API with a key, or the user's ChatGPT
//! plan.

use std::{sync::Arc, time::Instant};

use anyhow::Result;

use crate::{
    chatgpt::{self, ChatGpt},
    providers::{self, ChatMessage, ChatOptions, Endpoint},
    settings::{ModelRef, Providers},
};

#[derive(Clone)]
pub struct Llm {
    pub http: reqwest::Client,
    pub chatgpt: Arc<ChatGpt>,
}

impl Llm {
    pub async fn ask(&self, providers: &Providers, model: &ModelRef, messages: &[ChatMessage], options: &ChatOptions) -> Result<String> {
        let started = Instant::now();
        let answer = if model.provider == chatgpt::PROVIDER {
            providers::clean_llm_output(&self.chatgpt.chat(&model.model, messages, options).await?)
        } else {
            let ep = Endpoint::resolve(providers, &model.provider)?;
            providers::chat(&self.http, &ep, &model.model, messages, options).await?
        };
        log::info!("'{}' answered in {} ms", model.model, started.elapsed().as_millis());
        Ok(answer)
    }
}
