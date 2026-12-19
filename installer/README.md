# Packaging Nova on Windows

Run `./Build.ps1 -Package` from the engine directory in PowerShell. This runs the locked release tests, links the resources from Nova.rc, then builds a per-user MSI in a new installer/build-* directory. It leaves the original Nova.exe and the installed application alone.

The packaging path uses the x86_64-pc-windows-gnu Rust toolchain, MinGW binutils with windres, Node.js to pass the resource file through unchanged, and the Windows makecab, cscript and Windows Installer tools. The editor and exported games require none of these development tools to run.

The repository ships source and sample projects. After packaging, look for Nova.exe and Nova.msi in the new installer/build-* folder. To run the Windows smoke tests, copy the built Nova.exe to the repository root and run `./tests/windows/Smoke.ps1`. To repackage that versioned executable without compiling again, run `./installer/Build-Installer.ps1`.

The installer includes Nova.exe, README.md, the icon and shortcuts. Copy the editable Prism Run and Switchyard folders from Projects into the Projects folder beside the installed Nova.exe to try them.

For a new release, update Cargo.toml, Cargo.lock, Nova.rc, the version check in Build-Installer.ps1 and the product and file versions in package.js. Assign a new ProductCode once for the new release. Keep the UpgradeCode unchanged so Windows can find installed copies. Build-Installer.ps1 creates a fresh package code each time. The installer is unsigned.

