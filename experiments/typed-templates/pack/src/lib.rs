use serde::{Deserialize, Serialize};

#[cfg(feature = "askama")]
use askama::Template;
#[cfg(feature = "sailfish")]
use sailfish::Template;

#[derive(Serialize, Deserialize)]
pub struct Service {
    pub id: String,
    pub version: Option<String>,
}

pub struct Field<'a> {
    pub wire: &'a str,
    pub name: &'a str,
    pub ty: &'a str,
    pub optional: bool,
}

pub struct Model<'a> {
    pub name: &'a str,
    pub fields: &'a [Field<'a>],
}

pub fn quote(value: &str) -> String {
    format!("{value:?}")
}

#[derive(Template)]
#[cfg_attr(feature = "askama", template(path = "client.txt"))]
#[cfg_attr(feature = "sailfish", template(path = "client.stpl"))]
pub struct ClientTemplate<'a> {
    pub service: &'a Service,
}

pub fn client(service: &Service) -> String {
    ClientTemplate { service }
        .render()
        .expect("client template")
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Template)]
#[cfg_attr(feature = "askama", template(path = "models.txt"))]
#[cfg_attr(feature = "sailfish", template(path = "models.stpl"))]
struct ModelsTemplate<'a> {
    model: &'a Model<'a>,
}

#[cfg(not(target_arch = "wasm32"))]
pub fn models(model: &Model<'_>) -> String {
    ModelsTemplate { model }.render().expect("models template")
}

#[cfg(target_arch = "wasm32")]
mod guest {
    use std::cell::RefCell;

    // Each override gets a fresh instance. Retain the buffer until the host copies the result.
    thread_local! {
        static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn reserve(len: usize) -> *mut u8 {
        BUFFER.with_borrow_mut(|bytes| {
            bytes.resize(len, 0);
            bytes.as_mut_ptr()
        })
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn render_service_v1() -> u64 {
        BUFFER.with_borrow_mut(|bytes| {
            let service = postcard::from_bytes(bytes).expect("service v1");
            *bytes = super::client(&service).into_bytes();
            ((bytes.len() as u64) << 32) | bytes.as_ptr() as u64
        })
    }
}
