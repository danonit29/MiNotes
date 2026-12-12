@echo off
setlocal enabledelayedexpansion

set "ROOT_DIR=%~dp0"
if "%ROOT_DIR:~-1%"=="\" set "ROOT_DIR=%ROOT_DIR:~0,-1%"

echo ==================================================
echo [1/4] Kiem tra Rust (clippy, test, release FFI)
echo ==================================================
pushd "%ROOT_DIR%" || exit /b 1

cargo clippy --workspace --all-targets -- -D warnings
if errorlevel 1 (
    echo [ERROR] cargo clippy that bai!
    popd
    exit /b 1
)

cargo test --workspace
if errorlevel 1 (
    echo [ERROR] cargo test that bai!
    popd
    exit /b 1
)

cargo build --release -p minote-ffi
if errorlevel 1 (
    echo [ERROR] cargo build --release -p minote-ffi that bai!
    popd
    exit /b 1
)

echo ==================================================
echo [2/4] Kiem tra Flutter (analyze, test)
echo ==================================================
pushd "%ROOT_DIR%\minote.desktop.flutter" || (popd & exit /b 1)

call flutter analyze
if errorlevel 1 (
    echo [ERROR] flutter analyze that bai!
    popd
    popd
    exit /b 1
)

call flutter test
if errorlevel 1 (
    echo [ERROR] flutter test that bai!
    popd
    popd
    exit /b 1
)

echo ==================================================
echo [3/4] Build Flutter Windows Release
echo ==================================================
call flutter build windows --release
if errorlevel 1 (
    echo [ERROR] flutter build windows --release that bai!
    popd
    popd
    exit /b 1
)
popd

set "EXE_PATH=%ROOT_DIR%\minote.desktop.flutter\build\windows\x64\runner\Release\MiNotes.exe"
set "DLL_PATH=%ROOT_DIR%\minote.desktop.flutter\build\windows\x64\runner\Release\minote_ffi.dll"

if not exist "%EXE_PATH%" (
    echo [ERROR] Khong tim thay %EXE_PATH%
    popd
    exit /b 1
)
if not exist "%DLL_PATH%" (
    echo [ERROR] Khong tim thay %DLL_PATH%
    popd
    exit /b 1
)

echo ==================================================
echo [4/4] Tu kiem thu khoi chay MiNotes.exe (Smoke Test)
echo ==================================================
"%EXE_PATH%" --smoke-exit-ms 2000
if errorlevel 1 (
    echo [ERROR] Smoke test MiNotes.exe that bai voi ma loi %errorlevel%!
    popd
    exit /b 1
)

popd
echo ==================================================
echo [DONE] Build va Smoke Test thanh cong (0 Error, 0 Warning)!
echo EXE: %EXE_PATH%
echo DLL: %DLL_PATH%
echo ==================================================
exit /b 0
