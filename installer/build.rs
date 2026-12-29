fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=../assets/app.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../assets/app.ico");
        res.set("ProductName", "Bộ cài đặt Quản lí phòng máy AI");
        res.set("FileDescription", "Trình cài đặt Quản lí phòng máy AI (Máy giáo viên & Máy học sinh)");
        res.set("CompanyName", "Nguyễn Biên Cương — Trường THCS Nguyễn Đôn, xã Sơn Tịnh, tỉnh Quảng Ngãi");
        res.set("LegalCopyright", "© Nguyễn Biên Cương — Giáo viên dạy môn Tin học, Trường THCS Nguyễn Đôn, xã Sơn Tịnh, tỉnh Quảng Ngãi");
        res.set_manifest(
            r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="requireAdministrator" uiAccess="false" />
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>"#,
        );
        let _ = res.compile();
    }
}
