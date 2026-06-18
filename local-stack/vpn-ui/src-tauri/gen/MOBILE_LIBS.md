# Mobile libbox artifacts

PirateVPN mobile requires sing-box libbox:

- Android: `gen/android/libs/libbox.aar`
- iOS: `gen/apple/Libbox.xcframework`

Build:

```bash
make fetch-libbox
# or
LIBBOX_VERSION=1.13.13 ./scripts/fetch-libbox.sh all
```

Manual build (from sing-box repo at v1.13.13):

```bash
go run ./cmd/internal/build_libbox -target android
go run ./cmd/internal/build_libbox -target apple
```
