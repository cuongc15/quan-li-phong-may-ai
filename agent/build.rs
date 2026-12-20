fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=../assets/app.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../assets/app.ico");
        res.set("ProductName", "Quản lí phòng máy AI");
        res.set("FileDescription", "Máy trạm Học sinh — Quản lí phòng máy AI");
        res.set("CompanyName", "Nguyễn Biên Cương — Trường THCS Nguyễn Đôn, xã Sơn Tịnh, tỉnh Quảng Ngãi");
        res.set("LegalCopyright", "© Nguyễn Biên Cương — Giáo viên dạy môn Tin học, Trường THCS Nguyễn Đôn, xã Sơn Tịnh, tỉnh Quảng Ngãi");
        let _ = res.compile();
    }
}
