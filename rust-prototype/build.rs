use std::{env, fs, path::PathBuf, process::Command};

fn word(out: &mut Vec<u8>, value: u16) {
    out.extend(value.to_le_bytes());
}
fn dword(out: &mut Vec<u8>, value: u32) {
    out.extend(value.to_le_bytes());
}

// Standard Win32 .res entries. Build directly from the ICO so both the local
// GNU toolchain and the production MSVC toolchain use the same icon resources.
fn resource(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    dword(out, data.len() as u32);
    dword(out, 32);
    for value in [0xffff, kind, 0xffff, id] {
        word(out, value);
    }
    dword(out, 0);
    word(out, if kind == 0 { 0 } else { 0x1030 });
    word(out, if kind == 0 { 0 } else { 0x409 });
    dword(out, 0);
    dword(out, 0);
    out.extend(data);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

fn main() {
    println!("cargo:rerun-if-changed=../Assets/Brand/kien.ico");
    println!("cargo:rerun-if-env-changed=WINDIR");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let ico = fs::read("../Assets/Brand/kien.ico").expect("Kien icon missing");
    let read16 = |at| u16::from_le_bytes(ico[at..at + 2].try_into().unwrap());
    let read32 = |at| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!((read16(0), read16(2)), (0, 1), "Invalid ICO header");
    let count = read16(4);
    let mut res = Vec::new();
    resource(&mut res, 0, 0, &[]);
    let mut group = ico[..6].to_vec();
    for index in 0..count {
        let at = 6 + index as usize * 16;
        let size = read32(at + 8);
        let offset = read32(at + 12);
        resource(&mut res, 3, index + 1, &ico[offset..offset + size]);
        group.extend(&ico[at..at + 12]);
        word(&mut group, index + 1);
    }
    resource(&mut res, 14, 1, &group);
    // Request the Windows segment heap for the mixed sizes of image and UI allocations.
    resource(&mut res, 24, 1, br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
    <assemblyIdentity type="win32" name="Kien" version="1.0.0.0" processorArchitecture="*"/>
    <application xmlns="urn:schemas-microsoft-com:asm.v3">
        <windowsSettings>
            <heapType xmlns="http://schemas.microsoft.com/SMI/2020/WindowsSettings">SegmentHeap</heapType>
        </windowsSettings>
    </application>
</assembly>"#);
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bin=kien-rust=/MANIFEST:NO");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=src/gpu/lens.hlsl");
    // Compile once at build time. The player never loads the shader compiler.
    unsafe {
        use windows::{core::s, Win32::Graphics::Direct3D::Fxc::D3DCompile};
        let source = include_bytes!("src/gpu/lens.hlsl");
        let mut compiled = None;
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            s!("lens.hlsl"),
            None,
            None,
            s!("project"),
            s!("cs_5_0"),
            0,
            0,
            &mut compiled,
            None,
        )
        .expect("Compile Lens projection");
        let blob = compiled.unwrap();
        let bytes =
            std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
        fs::write(out.join("lens.cso"), bytes).unwrap();
    }
    let res_path = out.join("kien.res");
    let obj_path = out.join("kien-icon.obj");
    fs::write(&res_path, res).unwrap();
    // Windows includes CVTRES with .NET Framework; it produces ordinary COFF
    // objects accepted by both linkers and adds no app runtime dependency.
    let compiler = PathBuf::from(env::var_os("WINDIR").expect("WINDIR missing"))
        .join("Microsoft.NET/Framework64/v4.0.30319/cvtres.exe");
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "x86_64" => "X64",
        "aarch64" => "ARM64",
        "x86" => "X86",
        arch => panic!("Unsupported icon target: {arch}"),
    };
    let status = Command::new(compiler)
        .args(["/NOLOGO", "/READONLY"])
        .arg(format!("/MACHINE:{arch}"))
        .arg(format!("/OUT:{}", obj_path.display()))
        .arg(res_path)
        .status()
        .expect("Cannot run Windows resource converter");
    assert!(status.success(), "Cannot compile Kien icon resources");
    println!("cargo:rustc-link-arg-bin=kien-rust={}", obj_path.display());
}
