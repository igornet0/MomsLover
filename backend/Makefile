# Прокси к Makefile.build в корне репозитория.
# Из backend/:  make linux-arm64

REPO_ROOT := $(abspath $(dir $(lastword $(MAKEFILE_LIST)))/..)
BUILD_MK  := $(REPO_ROOT)/Makefile.build

.PHONY: help linux-amd64 linux-arm64 all clean amd64 arm64

help linux-amd64 linux-arm64 all clean amd64 arm64:
	@$(MAKE) -f "$(BUILD_MK)" $@

# make без цели → help
.DEFAULT_GOAL := help
