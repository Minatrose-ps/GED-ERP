//! Pont entre la page web et SilverDoc : une demande (en-tête JSON + corps) entre, une réponse sort.
use super::*;
use std::{cell::RefCell, pin::pin, task::{Context, Poll, Waker}};
use tower::ServiceExt;

/// Même usage que `axum::extract::ConnectInfo`, jamais présent ici : la demande vient toujours de cette page.
#[derive(Clone)]
pub struct ConnectInfo<T>(pub T);

/// Remplace `std::thread::spawn` : pas de second fil dans la page, le travail est fait tout de suite.
pub fn tout_de_suite(f: impl FnOnce()) { f() }

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    for _ in 0..100_000 { if let Poll::Ready(v) = f.as_mut().poll(&mut cx) { return v; } }
    panic!("demande sans fin")
}

thread_local! {
    static APP: RefCell<Option<Router>> = const { RefCell::new(None) };
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn reserver(n: usize) -> *mut u8 { Box::into_raw(vec![0u8; n].into_boxed_slice()) as *mut u8 }

#[unsafe(no_mangle)]
pub extern "C" fn demarrer() {
    std::panic::set_hook(Box::new(|i| log_line(&format!("ERREUR INTERNE : {i}"))));
    let r: anyhow::Result<()> = (|| {
        let db = db::open(&default_db_path()?)?;
        db::seed(&db.lock().unwrap())?;
        corbeille::purge(&db.lock().unwrap())?;
        APP.set(Some(app(api::AppState { db, port: 8080, ping: update::Windows::default() }, true)));
        Ok(())
    })();
    if let Err(e) = r { panic!("démarrage : {e}"); }
}

/// `n` octets reçus : longueur de l'en-tête (4 octets), en-tête JSON {method, url, headers}, corps. Rend la taille de la réponse, même format.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn demander(p: *mut u8, n: usize) -> usize {
    let data = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(p, n)) }.into_vec();
    let cut = 4 + u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
    let head: serde_json::Value = serde_json::from_slice(&data[4..cut]).unwrap();
    let mut req = axum::extract::Request::builder().method(head["method"].as_str().unwrap()).uri(head["url"].as_str().unwrap()).header(header::HOST, "localhost:8080");
    for (k, v) in head["headers"].as_object().into_iter().flatten() { req = req.header(k, v.as_str().unwrap_or("")); }
    let req = req.header(header::CONTENT_LENGTH, n - cut).body(axum::body::Body::from(data[cut..].to_vec())).unwrap();
    let app = APP.with_borrow(|a| a.clone()).expect("SilverDoc n'est pas démarré");
    let (parts, body) = block_on(app.oneshot(req)).unwrap().into_parts();
    let body = block_on(axum::body::to_bytes(body, usize::MAX)).unwrap();
    let headers: Vec<(String, String)> = parts.headers.iter().map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned())).collect();
    let head = serde_json::json!({"status": parts.status.as_u16(), "headers": headers}).to_string();
    OUT.with_borrow_mut(|o| {
        o.clear();
        o.extend_from_slice(&(head.len() as u32).to_le_bytes());
        o.extend_from_slice(head.as_bytes());
        o.extend_from_slice(&body);
        o.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn reponse() -> *const u8 { OUT.with_borrow(|o| o.as_ptr()) }

unsafe extern "C" { fn __wasm_call_ctors(); }

/// À appeler une fois avant tout : prépare la bibliothèque C (dossiers, variables). Sans elle, l'éditeur de liens
/// referait cette préparation à chaque appel.
#[unsafe(no_mangle)]
pub extern "C" fn _initialize() { unsafe { __wasm_call_ctors() } }
