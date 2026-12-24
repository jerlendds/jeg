#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p target
if [[ ! -f target/jsch.jar ]]; then
    curl -fLsS https://repo.maven.apache.org/maven2/com/github/mwiede/jsch/2.27.7/jsch-2.27.7.jar -o target/jsch.jar
fi
echo "dc9c937a9f56eb9e4028c56ff70a879eeb745de4d879e242e6a4d3cc386532be  target/jsch.jar" | sha256sum -c -
if [[ ! -f target/zxing.jar ]]; then
    curl -fLsS https://repo.maven.apache.org/maven2/com/google/zxing/core/3.5.4/core-3.5.4.jar -o target/zxing.jar
fi
echo "71de5d89341b5fcf5dd89da7f44e84d825d0e084cdf3ec77c9abe26b0f0ceb13  target/zxing.jar" | sha256sum -c -
if [[ ! -f target/termux-0.118.3.tar.gz ]]; then
    curl -fLsS --remove-on-error https://codeload.github.com/termux/termux-app/tar.gz/5b657c6adf4304e5198951ce815fe0205dcac29c -o target/termux-0.118.3.tar.gz
fi
echo "a79a8ae388caab56d4d6df8f80aa213c21090e3a1f605c28d7f93fb466d6e7ca  target/termux-0.118.3.tar.gz" | sha256sum -c -
if [[ ! -f target/annotation.jar ]]; then
    curl -fLsS --remove-on-error https://dl.google.com/dl/android/maven2/androidx/annotation/annotation/1.3.0/annotation-1.3.0.jar -o target/annotation.jar
fi
echo "97dc45afefe3a1e421da42b8b6e9f90491477c45fc6178203e3a5e8a05ee8553  target/annotation.jar" | sha256sum -c -
