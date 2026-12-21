# watchdawg — Rust core + Go dashboard server + TypeScript frontend
PREFIX ?= $(HOME)/.local
CARGO  ?= cargo
BUN    ?= bun
GO     ?= go

.PHONY: build build-rust build-web build-server install test test-rust test-guards test-py clean

build: build-rust build-web build-server
	@echo "✅ 构建完成: rust/target/release/watchdawg, server/bin/watchdawg-web"

build-rust:
	cd rust && $(CARGO) build --release

build-web:
	cd server && $(BUN) run build

build-server: build-web
	cd server && $(GO) build -o bin/watchdawg-web .

install: build-rust
	mkdir -p $(PREFIX)/bin
	cp rust/target/release/watchdawg $(PREFIX)/bin/watchdawg
	@echo "✅ 已安装到 $(PREFIX)/bin/watchdawg"

# 不需要 sudo、不会改动真实休眠设置：单元测试 + mock 驱动的保护逻辑集成测试
test: test-rust test-guards

test-rust:
	cd rust && $(CARGO) test

test-guards: build-rust
	bash rust/tests/guards.sh

test-py:
	@echo "no python tests"

clean:
	cd rust && $(CARGO) clean
	rm -rf server/bin
