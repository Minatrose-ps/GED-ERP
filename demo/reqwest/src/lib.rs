//! La démo ne se connecte à rien : toute demande échoue avec un message clair.
pub use http::{Method, StatusCode};
use std::{fmt, time::Duration};
#[derive(Debug)]
pub struct Error;
pub type Result<T> = std::result::Result<T, Error>;
impl fmt::Display for Error { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("Pas de connexion à Internet dans la version de démonstration") } }
impl std::error::Error for Error {}
impl Error { pub fn status(&self) -> Option<StatusCode> { None } pub fn is_timeout(&self) -> bool { false } pub fn is_connect(&self) -> bool { true } }
#[derive(Clone, Default)]
pub struct Client;
pub struct ClientBuilder;
pub struct RequestBuilder;
pub struct Response;
impl Client {
    pub fn builder() -> ClientBuilder { ClientBuilder }
    pub fn get(&self, _u: impl AsRef<str>) -> RequestBuilder { RequestBuilder }
    pub fn post(&self, _u: impl AsRef<str>) -> RequestBuilder { RequestBuilder }
    pub fn put(&self, _u: impl AsRef<str>) -> RequestBuilder { RequestBuilder }
    pub fn request(&self, _m: Method, _u: impl AsRef<str>) -> RequestBuilder { RequestBuilder }
}
impl ClientBuilder {
    pub fn user_agent(self, _: &str) -> Self { self }
    pub fn connect_timeout(self, _: Duration) -> Self { self }
    pub fn timeout(self, _: Duration) -> Self { self }
    pub fn build(self) -> Result<Client> { Ok(Client) }
}
impl RequestBuilder {
    pub fn header(self, _: impl AsRef<str>, _: impl ToString) -> Self { self }
    pub fn bearer_auth(self, _: impl ToString) -> Self { self }
    pub fn body(self, _: impl Into<Vec<u8>>) -> Self { self }
    pub fn json<T: serde::Serialize + ?Sized>(self, _: &T) -> Self { self }
    pub async fn send(self) -> Result<Response> { Err(Error) }
}
impl Response {
    pub fn status(&self) -> StatusCode { StatusCode::SERVICE_UNAVAILABLE }
    pub fn headers(&self) -> &http::HeaderMap { unreachable!() }
    pub async fn json<T: serde::de::DeserializeOwned>(self) -> Result<T> { Err(Error) }
    pub async fn bytes(self) -> Result<bytes::Bytes> { Err(Error) }
    pub async fn text(self) -> Result<String> { Err(Error) }
}
