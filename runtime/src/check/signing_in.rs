//! An identity site with a session cookie, and a shop on another host that signs in through it.

use std::{collections::HashMap, thread::sleep, time::Duration};

use super::{
    check,
    driver::{Driver, js},
    expect,
};

const REPORT_BACK: &str =
    "<title>ID</title><script>opener.postMessage('Robin','*');close()</script>";

/// What the identity site and the shop answer. Everything else is served elsewhere.
pub fn answer(path: &str, query: &str, headers: &HashMap<String, String>) -> Option<String> {
    let has_session = headers
        .get("cookie")
        .is_some_and(|cookies| cookies.contains("id=robin"));
    let redirect = |to: &str, cookie: &str| {
        format!(
            "HTTP/1.1 302 Found\r\nLocation: {to}\r\n{cookie}Content-Length: 0\r\nConnection: close\r\n\r\n"
        )
    };
    let page = |body: &str| {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    };
    match path {
        "/id/enter" => Some(redirect(
            "/id",
            "Set-Cookie: id=robin; HttpOnly; Path=/\r\n",
        )),
        "/id" if !has_session => Some(page("<title>ID</title>signed out")),
        "/id" => Some(match query.split_once("back=") {
            Some((_, back)) => {
                let back = back.replace("%3A", ":").replace("%2F", "/");
                redirect(&back, "")
            }
            None if query == "how=popup" => page(REPORT_BACK),
            None => page("<title>ID</title>signed in"),
        }),
        "/shop/back" => Some(redirect(
            "/shop",
            "Set-Cookie: shop=in; HttpOnly; Path=/\r\n",
        )),
        _ => None,
    }
}

impl Driver {
    pub fn signing_in(&self) {
        let port = js(&self.site, "location.port");
        self.front()
            .go_to(&format!("http://id.test:{port}/id/enter"), "ID");
        self.front().sign_in_to_shop(&port, true);
        self.set_tabs(false);
        self.tidy();
        self.sign_in_to_shop(&port, false);
        self.set_tabs(true);
        self.click_command("home");
        self.wait("back home", || self.title().starts_with("Home"));
    }

    /// Types an address into the field.
    pub fn go_to(&self, address: &str, title: &str) {
        // The page may be there already, and must not be taken for the new one.
        js(&self.site, "(document.title='Old',1)");
        self.key("l", 37, true);
        js(&self.toolbar, &format!("(entry.value='{address}',1)"));
        self.key("\r", 36, false);
        self.wait(&format!("{title} opens from the field"), || {
            js(&self.site, "document.title+document.readyState") == format!("{title}complete")
        });
    }

    fn sign_in_to_shop(&self, port: &str, tabs: bool) {
        let how = if tabs { "with tabs" } else { "without tabs" };
        self.go_to(&format!("http://shop.test:{port}/shop"), "Shop");
        let state = || js(&self.site, "document.getElementById('state')?.textContent");
        self.click(&self.site, "popup");
        self.until(|| state() == "signed in as Robin" && self.popups().is_empty());
        expect(
            &format!("a pop-up signs in {how}"),
            format!("{}, {} open", state(), self.popups().len()),
            "signed in as Robin, 0 open",
        );
        js(&self.site, "(location.reload(),1)");
        sleep(Duration::from_millis(500));
        self.click(&self.site, "unsized");
        sleep(Duration::from_millis(1500));
        let seen = state();
        if tabs {
            expect(
                "so does a new tab that keeps its opener",
                seen,
                "signed in as Robin",
            );
        } else {
            check(
                "a sign-in in a new tab without a size can't report back without tabs",
                self.title() == "ID",
                self.title(),
            );
            self.go_to(&format!("http://shop.test:{port}/shop"), "Shop");
        }
        self.click(&self.site, "redirect");
        self.wait(&format!("a redirect signs in {how}"), || {
            state() == "signed in by redirect"
        });
    }
}
