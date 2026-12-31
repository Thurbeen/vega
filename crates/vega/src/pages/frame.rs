use std::sync::Arc;

use super::reach::{self, Reach, Stops};
use super::serve::{SANDBOX, Server};
use super::{ALLOWED, live::Outside};
use crate::web::{self, Asked, Exchange, Limits, Listener, Rules, Site};

const AROUND: &str = include_str!("../../page/around.html");
const HTML: &str = "text/html; charset=utf-8";

struct Around {
    policy: String,
    html: String,
}

impl Site for Around {
    fn rules(&self) -> Rules {
        Rules::new()
    }

    fn answer(&self, exchange: Exchange, asked: &Asked<'_>) {
        if asked.path.is_empty() && asked.request.method == "GET" {
            let exchange = exchange.under(self.policy.clone());
            web::reply(exchange, 200, HTML, self.html.as_bytes(), &[]);
        } else {
            web::not_found(exchange);
        }
    }
}

#[derive(Debug)]
pub struct Framed {
    url: String,
    task: String,
    stops: Arc<Stops>,
    stopped_before: u64,
    _around: Option<Listener<Around>>,
}

impl Framed {
    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn is_stopped(&self) -> bool {
        self.stops.count(&self.task) != self.stopped_before
    }
}

fn in_an_attribute(url: &str) -> String {
    url.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

fn around(
    url: &str,
    origin: &str,
    framed_by: &str,
    limits: Limits,
) -> web::Result<(String, Listener<Around>)> {
    let name = format!("{}.localhost", web::random_hex(16)?);
    let mut holder = String::new();
    let listener = Listener::open(limits, [&name, &name], |[host, _]| {
        holder = format!("http://{host}/");
        Around {
            policy: format!(
                "default-src 'none'; style-src 'unsafe-inline'; frame-src {origin}; base-uri 'none'; form-action 'none'; frame-ancestors {framed_by}"
            ),
            html: AROUND
                .replace("SANDBOX", SANDBOX)
                .replace("ADDRESS", &in_an_attribute(url)),
        }
    })?;
    Ok((holder, listener))
}

impl Server {
    pub fn frame(&self, url: &str, outside: &Outside, reach: Reach) -> web::Result<Framed> {
        let task = outside.task.clone();
        let kept = self.files().dir.join(&task).join(ALLOWED);
        match reach {
            Reach::Never => {
                reach::forget(&kept)?;
                self.stops.stop(&task);
            }
            Reach::ForTask => reach::allow(&kept, std::slice::from_ref(&outside.origin))?,
            _ => {}
        }
        let stopped_before = self.stops.count(&task);
        let may = match reach {
            Reach::Once => true,
            Reach::Nothing => false,
            _ => reach::allowed(&kept).contains(&outside.origin),
        };
        let made = may
            .then(|| around(url, &outside.origin, &self.framed_by, self.limits))
            .transpose()?;
        let (url, around) = made.unzip();
        Ok(Framed {
            url: url.unwrap_or_default(),
            task,
            stops: Arc::clone(&self.stops),
            stopped_before,
            _around: around,
        })
    }
}
