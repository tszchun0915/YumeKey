fn main() {
    #[cfg(windows)]
    {
        if std::path::Path::new("assets/icon.ico").exists() {
            let mut res = winres::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.set("ProductName", "YumeKey");
            res.set("FileDescription", "YumeKey - Dreamy Gaming Macro & Auto Clicker");
            let _ = res.compile();
        }
    }
}
