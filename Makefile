PYTHON ?= python3

.PHONY: build test install uninstall clean

build:
	$(PYTHON) scripts/build_zipapp.py

test:
	PYTHONPATH=src $(PYTHON) -m unittest discover -s tests -v

install: build
	bash install.sh

uninstall:
	bash uninstall.sh

clean:
	rm -rf dist build *.egg-info src/lx/__pycache__ tests/__pycache__
