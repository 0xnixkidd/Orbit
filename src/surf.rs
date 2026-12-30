// All page actions stay in the current WebView, including the gamepad pointer.
impl Viewer {
    pub fn is_browser(&self) -> bool {
        matches!(&self.page, Page::Internet(..))
    }
    pub fn direct_download(&mut self) {
        // A pasted installer link may supply an attachment in place of HTML.
        // Preserve the view for the transfer, then return to the native start page.
        if !self.loaded && self.is_browser() {
            self.desk.home = true;
            self.desk.address.clear();
            self.url.clear();
            self.error = None;
        }
    }
    fn perform(&mut self, task: Task) {
        match task {
            Task::Address => self.search_requested = true,
            Task::Visit(url) => self.visit(url.into()),
            Task::Downloads => self.desk.show_downloads = true,
            Task::Back if self.desk.home && !self.url.is_empty() => self.desk.home = false,
            Task::Back => self.close = true,
            Task::None => {}
        }
    }
    fn visit(&mut self, url: String) {
        if !web::allowed(&url) {
            return;
        }
        let Page::Internet(_, sink) = &self.page else {
            return;
        };
        let page = Page::Internet(url.clone(), sink.clone());
        if let Some(view) = &self.view {
            self.desk.home = false;
            self.wide = false;
            self.opened = Instant::now();
            self.error = None;
            self.url = url;
            self.page = page;
            if unsafe { view.web.Navigate(&HSTRING::from(&self.url)) }.is_err() && !self.loaded {
                self.error = Some(web::ERROR);
            }
        } else {
            *self = Self::open(self.hwnd, page);
        }
    }
    pub fn finish_address(&mut self, input: Option<&str>) {
        if !std::mem::take(&mut self.keyboard_active) || !self.is_browser() {
            return;
        }
        if let Some(url) = input.and_then(|q| web::destination(q).ok()) {
            self.visit(url);
        }
    }
    pub fn cover(&mut self, value: bool) {
        self.desk.covered = value;
        if value {
            if let Some(v) = &self.view {
                unsafe {
                    let _ = v.child.0.SetIsVisible(false);
                }
            }
        }
    }
    pub fn pointer(&mut self, held: u16, pressed: u16, dt: f32) -> bool {
        if !self.is_browser()
            || self.desk.home
            || self.desk.covered
            || self.keyboard_active
            || !self.loaded
        {
            return false;
        }
        let click = pressed & 0x1000 != 0;
        let axis = |neg, pos| i32::from(held & pos != 0) - i32::from(held & neg != 0);
        let dx = axis(4, 8);
        let dy = axis(1, 2);
        let scroll = crate::system::browser_scroll();
        if dx != 0 || dy != 0 || scroll != 0 || click {
            // Outside the gamepad path Orbit never injects a pointer into a webpage.
            let speed = if pressed & 15 != 0 {
                5
            } else {
                (dt.min(0.06) * 560.).round() as i32
            };
            let script = include_str!("web-pad.js");
            self.js(&format!(
                "{script}({},{},{},{click})",
                dx * speed,
                dy * speed,
                scroll * speed * 2
            ));
        }
        click
    }
}

// An in-memory response for the optional integration test. No external game,
// executable, or WebView user profile is needed to exercise downloading.
#[cfg(test)]
unsafe fn test_site(web: &ICoreWebView2) -> WinResult<()> {
    use ::windows::Win32::UI::Shell::SHCreateMemStream;
    let env = web.cast::<ICoreWebView2_2>()?.Environment()?;
    let mut token = 0;
    web.AddWebResourceRequestedFilter(
        &HSTRING::from("https://orbit.invalid/*"),
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
    )?;
    web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move|_,args|{
        let Some(args)=args else{return Ok(());};
        let mut ptr=PWSTR::null();
        args.Request()?.Uri(&mut ptr)?;
        let url=CoTaskMemPWSTR::from(ptr).to_string();
        let mut zip=[0u8;22];
        zip[..4].copy_from_slice(b"PK\x05\x06");
        let (buf,head):(&[u8],&str)=match url.as_str(){
            "https://orbit.invalid/"=>(br#"<html><body><a href="/orbit.zip" style="position:fixed;inset:0;background:#333">Test</a></body></html>"#,"Content-Type: text/html"),
            "https://orbit.invalid/orbit.zip"=>(&zip,"Content-Type: application/zip\r\nContent-Disposition: attachment; filename=\"orbit.zip\""),
            _=>(b" ","Content-Type: text/plain"),
        };
        let stream=SHCreateMemStream(Some(buf)).unwrap();
        let response=env.CreateWebResourceResponse(&stream,200,&HSTRING::from("OK"),&HSTRING::from(format!("{head}\r\nContent-Length: {}\r\nCache-Control: no-store",buf.len())))?;
        args.SetResponse(&response)
    })),&mut token)
}
