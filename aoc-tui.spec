# Rust binary crate. COPR builds run offline, so all crates are vendored into
# Source1 by .copr/Makefile at SRPM creation time.

# No point building debuginfo for the vendored Rust tree.
%global debug_package %{nil}

Name:           aoc-tui
Version:        0.7.0
Release:        1%{?dist}
Summary:        A TUI for Advent of Code

# After the first successful build, put the combined license expression from
# LICENSE.dependencies / %%cargo_license_summary here.
License:        GPL-3.0-only 
URL:            https://github.com/craftty-org/aoc-tui
Source0:        %{url}/archive/refs/tags/v%{version}.tar.gz#/%{name}-%{version}.tar.gz
# Created by .copr/Makefile (cargo vendor + vendor-config.toml)
Source1:        %{name}-%{version}-vendor.tar.xz

ExclusiveArch:  %{rust_arches}

BuildRequires:  cargo-rpm-macros >= 24
BuildRequires:  gcc
BuildRequires:  pkgconfig

%description
aoc-tui is a terminal user interface for Advent of Code. It lets you browse
puzzles and work with the Advent of Code site from the terminal.

%prep
%autosetup -n %{name}-%{version} -a1 -p1
mkdir -p .cargo
cp -f vendor-config.toml .cargo/config.toml

%build
export RUSTFLAGS="%{build_rustflags}"
%{__cargo} build %{__cargo_common_opts} --offline --release
%{cargo_license_summary}
%{cargo_license} > LICENSE.dependencies
%{cargo_vendor_manifest}

%install
install -Dpm 0755 target/release/%{name} %{buildroot}%{_bindir}/%{name}

%files
%license LICENSE
%license LICENSE.dependencies
%license cargo-vendor.txt
%doc README.md
%{_bindir}/%{name}

%changelog
* Mon Dec 14 2026 Your Name <you@example.com> - 0.7.0-1
- Initial COPR package
