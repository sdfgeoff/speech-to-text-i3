.PHONY: all build package package-parakeet run run-parakeet test clean

BIN := target/release/speech_to_text_tray
BUNDLED := target/release/speech_to_text_tray.single
MODEL := models/ggml-small.en.bin
PARAKEET_MODEL := models/parakeet
PARAKEET_BUNDLED := target/release/speech_to_text_tray.parakeet.single

all: package

build:
	cargo build --release

package: build
	scripts/package-single-file.sh $(BIN) $(MODEL) $(BUNDLED)

package-parakeet: build
	scripts/package-single-file.sh $(BIN) $(PARAKEET_MODEL) $(PARAKEET_BUNDLED)

run: package
	./$(BUNDLED) -v

run-parakeet: package-parakeet
	./$(PARAKEET_BUNDLED) -v

# Fast local verification target
test:
	cargo test

clean:
	cargo clean
	rm -f $(BUNDLED) $(PARAKEET_BUNDLED)
