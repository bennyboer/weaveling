use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Function, Object, Reflect, Uint8Array};
use sockets::Frame;
use sockets::in_the_page::Socket;
use tokio::sync::mpsc;
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::wasm_bindgen;

use crate::shared::networking::in_page::Asked;

const SWITCHING_PROTOCOLS: u16 = 101;
const CLOSED_NORMALLY: u16 = 1000;
const CLOSED_ABNORMALLY: u16 = 1006;

#[wasm_bindgen(raw_module = "../js/shell.js")]
extern "C" {
    #[wasm_bindgen(js_name = openingSocketsWith)]
    fn opening_sockets_with(open: &Closure<dyn Fn(String) -> PageSocket>);
}

/// Has `reconnecting.js` open each socket to the app in the page, instead of a WebSocket to a server.
pub(super) fn offered() {
    let open = Closure::<dyn Fn(String) -> PageSocket>::new(
        crate::shared::networking::in_page::socket::opened,
    );
    opening_sockets_with(&open);
    open.forget();
}

/// A socket to the app in the page, shaped like the browser's WebSocket as far as `reconnecting.js` uses it:
/// it is told what to call once open, with each message and once closed, and it sends and closes.
#[wasm_bindgen]
pub struct PageSocket {
    told: Rc<Told>,
    saying: mpsc::UnboundedSender<Frame>,
}

/// Whom a socket calls, as `reconnecting.js` sets them after it opened the socket.
#[derive(Default)]
struct Told {
    opened: RefCell<Option<Function>>,
    heard: RefCell<Option<Function>>,
    closed: RefCell<Option<Function>>,
}

#[wasm_bindgen]
impl PageSocket {
    #[wasm_bindgen(setter)]
    pub fn set_onopen(&self, told: Function) {
        self.told.opened.replace(Some(told));
    }

    #[wasm_bindgen(setter)]
    pub fn set_onmessage(&self, told: Function) {
        self.told.heard.replace(Some(told));
    }

    #[wasm_bindgen(setter)]
    pub fn set_onclose(&self, told: Function) {
        self.told.closed.replace(Some(told));
    }

    /// Sends a text as text and anything else as bytes, as a WebSocket does.
    pub fn send(&self, data: JsValue) {
        let frame = match data.as_string() {
            Some(text) => Frame::Text(text),
            None => Frame::Binary(Uint8Array::new(&data).to_vec().into()),
        };
        let _ = self.saying.send(frame);
    }

    pub fn close(&self) {
        let _ = self.saying.send(Frame::Close(None));
    }
}

impl Told {
    fn call(told: &RefCell<Option<Function>>, event: &JsValue) {
        if let Some(told) = told.borrow().as_ref() {
            let _ = told.call1(&JsValue::NULL, event);
        }
    }

    fn open(&self) {
        Self::call(&self.opened, &JsValue::UNDEFINED);
    }

    fn hear(&self, data: JsValue) {
        Self::call(
            &self.heard,
            &crate::shared::networking::in_page::socket::event("data", &data),
        );
    }

    fn close(&self, code: u16) {
        Self::call(
            &self.closed,
            &crate::shared::networking::in_page::socket::event("code", &JsValue::from(code)),
        );
    }
}

fn event(name: &str, value: &JsValue) -> JsValue {
    let event = Object::new();
    let _ = Reflect::set(&event, &JsValue::from_str(name), value);

    event.into()
}

/// Opens the socket at once, so `reconnecting.js` can set whom it calls,
/// and asks the app for it on the page's next turn.
fn opened(path: String) -> PageSocket {
    let told = Rc::new(Told::default());
    let (saying, said) = mpsc::unbounded_channel();
    wasm_bindgen_futures::spawn_local(crate::shared::networking::in_page::socket::served(
        path,
        told.clone(),
        said,
    ));

    PageSocket { told, saying }
}

/// Asks the app for the socket, then carries its frames.
/// It is told open and closed on a later turn of the page than the one it was asked on, as a WebSocket is.
async fn served(path: String, told: Rc<Told>, said: mpsc::UnboundedReceiver<Frame>) {
    let (ours, theirs) = Socket::pair();
    let asked = Asked {
        method: "GET".to_owned(),
        address: path,
        headers: Vec::new(),
        body: Vec::new(),
    };
    let status = crate::shared::networking::in_page::answering()
        .connect(asked, theirs)
        .await;
    crate::shared::networking::http::a_moment(0).await;
    if status != SWITCHING_PROTOCOLS {
        told.close(CLOSED_ABNORMALLY);
        return;
    }
    told.open();
    let code = crate::shared::networking::in_page::socket::carried(ours, &told, said).await;
    crate::shared::networking::http::a_moment(0).await;
    told.close(code);
}

/// Carries frames both ways until either end closes, and tells the code it closed with.
async fn carried(mut socket: Socket, told: &Told, mut said: mpsc::UnboundedReceiver<Frame>) -> u16 {
    loop {
        tokio::select! {
            heard = socket.recv() => match heard {
                Some(Ok(Frame::Text(text))) => told.hear(JsValue::from(text)),
                Some(Ok(Frame::Binary(bytes))) => {
                    told.hear(Uint8Array::from(bytes.as_ref()).buffer().into());
                }
                Some(Ok(Frame::Close(closing))) => {
                    return closing.map_or(CLOSED_NORMALLY, |closing| closing.code);
                }
                Some(Err(_)) | None => return CLOSED_ABNORMALLY,
            },
            saying = said.recv() => match saying {
                Some(Frame::Close(closing)) => {
                    let _ = socket.send(Frame::Close(closing)).await;
                    return CLOSED_NORMALLY;
                }
                Some(frame) => {
                    if socket.send(frame).await.is_err() {
                        return CLOSED_ABNORMALLY;
                    }
                }
                None => return CLOSED_NORMALLY,
            },
        }
    }
}
