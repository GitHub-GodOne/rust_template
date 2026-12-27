//! Authorizations for password-protected public links. Bind the grant to
//! the current resource and revision. No passwords are recovered or stored.
use crate::{errors::ApiResult, responses};
use axum::http::{header, HeaderValue};
use loco_rs::{app::AppContext, prelude::Response};
use ring::hmac;

pub(super) struct Grant {
    key: hmac::Key,
    scope: String,
}
impl Grant {
    pub fn new(ctx: &AppContext, scope: String) -> ApiResult<Self> {
        let secret = &ctx.config.get_jwt_config()?.secret;
        let signing = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
        let subkey = hmac::sign(&signing, b"public-access/invitation/v1");
        Ok(Self {
            key: hmac::Key::new(hmac::HMAC_SHA256, subkey.as_ref()),
            scope,
        })
    }
    fn token(&self) -> String {
        hex::encode(hmac::sign(&self.key, self.scope.as_bytes()).as_ref())
    }
    pub fn issue(&self) -> Response {
        let mut result = responses::ok(serde_json::json!({"access":self.token()}));
        result.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-store"),
        );
        result
    }
    pub fn accepts(&self, token: &str) -> bool {
        let mut tag = [0; 32];
        hex::decode_to_slice(token, &mut tag).is_ok()
            && hmac::verify(&self.key, self.scope.as_bytes(), &tag).is_ok()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invitation_is_scoped_to_current_resource_revision() {
        let grant = |scope: &str| Grant {
            key: hmac::Key::new(hmac::HMAC_SHA256, b"local test"),
            scope: scope.into(),
        };
        let current = grant("space:1:4");
        let token = current.token();
        assert!(current.accepts(&token));
        assert!(!current.accepts("wrong"));
        assert!(!grant("space:1:5").accepts(&token));
        assert!(!grant("space:2:4").accepts(&token));
        assert!(!grant("file:1:4").accepts(&token));
    }
}
