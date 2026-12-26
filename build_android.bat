@echo off
setlocal EnableExtensions

cd /d "%~dp0"

if not defined ANDROID_SDK_ROOT set "ANDROID_SDK_ROOT=D:\Android\sdk"
if not defined ANDROID_HOME set "ANDROID_HOME=D:\Android\sdk"
if not defined ANDROID_NDK_HOME set "ANDROID_NDK_HOME=D:\Android\ndk-r27c"
if not defined JAVA_HOME set "JAVA_HOME=D:\Android\jdk-21"

echo [1/4] Building Rust Core for Android (arm64-v8a, API 24+)...
cargo ndk -t arm64-v8a --platform 24 -o "%~dp0minote.android.flutter\android\app\src\main\jniLibs" build --release -p minote-ffi
if errorlevel 1 exit /b %errorlevel%

echo [2/4] Analyzing Flutter Android project...
pushd "%~dp0minote.android.flutter"
call flutter analyze
if errorlevel 1 (
  popd
  exit /b 1
)

echo [3/4] Running Flutter Android widget tests...
call flutter test
if errorlevel 1 (
  popd
  exit /b 1
)

echo [4/4] Building Android release APK (arm64-v8a)...
call flutter build apk --release --target-platform android-arm64
set "APK_ERR=%errorlevel%"
popd
if not "%APK_ERR%"=="0" exit /b %APK_ERR%

echo.
echo Built APK: %~dp0minote.android.flutter\build\app\outputs\flutter-apk\app-release.apk
exit /b 0
