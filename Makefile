.PHONY: all build package run test clean

BIN := target/release/speech_to_text_tray
BUNDLED := target/release/speech_to_text_tray.single
MODEL := models/ggml-medium.en-q5_0.bin

all: package

build:
	cargo build --release

package: build
	scripts/package-single-file.sh $(BIN) $(MODEL) $(BUNDLED)

run: package
	./$(BUNDLED) -v

# Fast local verification target
test:
	cargo test

clean:
	cargo clean
	rm -f $(BUNDLED)
