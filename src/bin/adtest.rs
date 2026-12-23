use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;

use gtk::glib;
use gtk::glib::translate::ToGlibPtr;

struct Store(*mut webkit2gtk::ffi::WebKitUserContentFilterStore);

struct CallbackData {
    store: *mut webkit2gtk::ffi::WebKitUserContentFilterStore,
}

unsafe extern "C" fn save_cb(
    _source: *mut glib::gobject_ffi::GObject,
    res: *mut gio::ffi::GAsyncResult,
    user_data: glib::ffi::gpointer,
) {
    let data = unsafe { Box::from_raw(user_data as *mut CallbackData) };
    let mut err: *mut glib::ffi::GError = ptr::null_mut();
    let filter = unsafe {
        webkit2gtk::ffi::webkit_user_content_filter_store_save_finish(
            data.store,
            res,
            &mut err,
        )
    };
    if filter.is_null() {
        let msg = if !err.is_null() {
            unsafe { CStr::from_ptr((*err).message).to_string_lossy().into_owned() }
        } else {
            "unknown error".to_string()
        };
        eprintln!("COMPILE FAILED: {msg}");
    } else {
        println!("COMPILE OK: filter={filter:?}");
        unsafe { glib::gobject_ffi::g_object_unref(filter as *mut _) };
    }
    unsafe { gtk::main_quit() };
}

fn main() {
    gtk::init().unwrap();
    let args: Vec<String> = std::env::args().collect();
    let path = &args[1];
    let source = std::fs::read(path).unwrap();
    println!("source bytes: {}", source.len());
    let store_path = CString::new("/tmp/opencode/filterstore").unwrap();
    unsafe {
        let store = webkit2gtk::ffi::webkit_user_content_filter_store_new(store_path.as_ptr());
        println!("store: {:p}", store);
        let bytes = glib::Bytes::from(&source[..]);
        let ident = CString::new("testlist").unwrap();
        let data = Box::into_raw(Box::new(CallbackData { store }));
        webkit2gtk::ffi::webkit_user_content_filter_store_save(
            store,
            ident.as_ptr(),
            bytes.to_glib_none().0,
            ptr::null_mut(),
            Some(save_cb),
            data as glib::ffi::gpointer,
        );
        gtk::main();
        let _ = store;
    }
}
