// The functions NEXORA offers.
#[link(wasm_import_module = "nexora")]
unsafe extern "C" {
    /// Copies the waiting message to `at`.
    fn read(at: *mut u8);
    /// Asks for something; gives the length of the answer, to `read`.
    fn call(at: *const u8, length: usize) -> usize;
    /// Answers the event.
    fn answer(at: *const u8, length: usize);
}

fn ask(request: &str) -> String {
    let mut bytes = vec![0; unsafe { call(request.as_ptr(), request.len()) }];
    unsafe { read(bytes.as_mut_ptr()) };
    String::from_utf8(bytes).unwrap_or_default()
}

/// NEXORA calls this for each event: a page opened, a button pressed.
#[unsafe(no_mangle)]
pub extern "C" fn nexora_run(length: usize) {
    let mut event = vec![0; length];
    unsafe { read(event.as_mut_ptr()) };

    // {"ok":[{"id":"…","name":"…"}]}, or {"error":"…"} when refused.
    let projects = ask(r#"{"call":"projects.list"}"#);
    let count = projects.matches(r#""id":"#).count();

    let page = format!(
        r#"{{"screen":{{"blocks":[
            {{"type":"heading","text":"Hello"}},
            {{"type":"text","text":"You have {count} projects."}}
        ]}}}}"#
    );
    unsafe { answer(page.as_ptr(), page.len()) };
}
