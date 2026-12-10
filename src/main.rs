use std::env;
use reqwest::blocking::Client;
use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceError {
    MissingEnvironment(&'static str),
    Api { code: String, message: String },
    Transport(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    Control,
    ReminderFirst,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NonprofitRequest {
    pub nonprofit_id: String,
    pub donor_receipts: u32,
    pub volunteer_reminders: u32,
    pub campaign_reports: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assignment {
    pub user_id: String,
    pub variant: Variant,
    pub profile_request: HttpRequest,
    pub flag_request: HttpRequest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: &'static str,
    pub url: String,
    pub authorization: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Envelope {
    pub ok: bool,
    pub data: Option<String>,
    pub error: Option<ApiError>,
    pub metadata: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
}

pub struct InfraiClient {
    base_url: String,
    key: String,
    http: Client,
}

impl InfraiClient {
    pub fn from_env() -> Result<Self, ServiceError> {
        let key = env::var("INFRAI_API_KEY").map_err(|_| ServiceError::MissingEnvironment("INFRAI_API_KEY"))?;
        let base_url = env::var("INFRAI_BASE_URL").unwrap_or_else(|_| "https://api.infrai.cc/v1".to_string());
        Ok(Self { base_url, key, http: Client::new() })
    }

    fn request(&self, method: &'static str, path: String) -> HttpRequest {
        HttpRequest { method, url: format!("{}{}", self.base_url, path), authorization: format!("Bearer {}", self.key) }
    }

    pub async fn assignment(&self, flag_key: &str, user_id: &str) -> Result<Assignment, ServiceError> {
        if flag_key.is_empty() || user_id.is_empty() {
            return Err(ServiceError::MissingEnvironment("INFRAI_FLAG_KEY or INFRAI_USER_ID"));
        }
        // flags.get_value reads the existing flag for this explicit user key.
        let flag_request = self.request("GET", format!("/flags/get_value/{}", flag_key));
        let profile_request = self.request("GET", format!("/auth/user/get/{}", user_id));
        let flag: Envelope = self.send(&flag_request)?;
        self.decode_envelope(flag)?;
        let profile: Envelope = self.send(&profile_request)?;
        self.decode_envelope(profile)?;
        let variant = stable_variant(user_id);
        Ok(Assignment { user_id: user_id.to_string(), variant, profile_request, flag_request })
    }

    fn send(&self, request: &HttpRequest) -> Result<Envelope, ServiceError> {
        self.http
            .get(&request.url)
            .header("Authorization", &request.authorization)
            .send()
            .map_err(|error| ServiceError::Transport(error.to_string()))?
            .json()
            .map_err(|error| ServiceError::Transport(error.to_string()))
    }

    pub fn decode_envelope(&self, response: Envelope) -> Result<String, ServiceError> {
        if !response.ok {
            let error = response.error.unwrap_or(ApiError { code: "UNKNOWN".to_string(), message: "request rejected".to_string() });
            return Err(ServiceError::Api { code: error.code, message: error.message });
        }
        Ok(response.data.unwrap_or_default())
    }
}

pub async fn handle(client: &InfraiClient, input: NonprofitRequest, flag_key: &str, user_id: &str) -> Result<String, ServiceError> {
    let assignment = client.assignment(flag_key, user_id).await?;
    let order = match assignment.variant {
        Variant::Control => "receipts, reminders, reports",
        Variant::ReminderFirst => "reminders, receipts, reports",
    };
    Ok(format!("{}: {} [{}]", input.nonprofit_id, order, assignment.user_id))
}

fn stable_variant(user_id: &str) -> Variant {
    let hash = user_id.bytes().fold(0u8, |sum, byte| sum.wrapping_add(byte));
    if hash % 2 == 0 { Variant::Control } else { Variant::ReminderFirst }
}

fn main() {
    let client = InfraiClient::from_env().expect("INFRAI_API_KEY is required");
    let input = NonprofitRequest { nonprofit_id: "harbor-community".to_string(), donor_receipts: 42, volunteer_reminders: 18, campaign_reports: 3 };
    let flag_key = env::var("INFRAI_FLAG_KEY").expect("INFRAI_FLAG_KEY is required");
    let user_id = env::var("INFRAI_USER_ID").expect("INFRAI_USER_ID is required");
    println!("{}", block_on(handle(&client, input, &flag_key, &user_id)).expect("assignment failed"));
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
    fn no_op(_: *const ()) {}
    fn clone(_: *const ()) -> RawWaker { RawWaker::new(std::ptr::null(), &VTABLE) }
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, no_op, no_op, no_op);
    let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
    let mut context = Context::from_waker(&waker);
    let mut future = Box::pin(future);
    loop { if let Poll::Ready(value) = future.as_mut().poll(&mut context) { return value; } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assignment_is_stable_for_the_same_user() {
        assert_eq!(stable_variant("member-108"), stable_variant("member-108"));
        assert_ne!(stable_variant("member-108"), stable_variant("member-109"));
    }

    #[test]
    fn rejected_envelope_becomes_typed_error() {
        let client = InfraiClient { base_url: "https://api.infrai.cc/v1".to_string(), key: "from-test".to_string(), http: Client::new() };
        let result = client.decode_envelope(Envelope { ok: false, data: None, error: Some(ApiError { code: "INVALID_ARGUMENT".to_string(), message: "bad input".to_string() }), metadata: None });
        assert_eq!(result, Err(ServiceError::Api { code: "INVALID_ARGUMENT".to_string(), message: "bad input".to_string() }));
    }
}
