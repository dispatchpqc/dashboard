set -euo pipefail
cd "$(dirname "$0")"
sdk=$1
dir=out/Payload
opt=-O
platform=arm64-apple-ios17.0
if [[ $sdk == iphonesimulator ]]; then
  dir=out/sim
  opt=-Onone
  platform="$(uname -m)-apple-ios17.0-simulator"
fi
app="$dir/WorkHub.app"
mkdir -p "$app"
cp Info.plist Resources/* "$app/"
sips -z 120 120 Resources/Logo.png --out "$app/Icon-60@2x.png"
sips -z 180 180 Resources/Logo.png --out "$app/Icon-60@3x.png"
plutil -lint "$app/Info.plist"
xcrun --sdk "$sdk" swiftc -swift-version 5 -parse-as-library "$opt" -sdk "$(xcrun --sdk "$sdk" --show-sdk-path)" -target "$platform" -module-name WorkHub App/*.swift -o "$app/WorkHub"
if [[ $sdk == iphoneos ]]; then
  cd out
  zip -qry WorkHub-iOS.ipa Payload
  unzip -tq WorkHub-iOS.ipa
else
  codesign --force --sign - "$app"
fi
