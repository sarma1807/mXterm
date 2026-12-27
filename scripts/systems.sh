# The systems that get an archive of their own. Read by the scripts for the release.

# Name in the archive, build it contains, package manager, and where it is tested.
#   native    built here, on Rocky Linux 10, for x86-64-v3 processors
#   portable  built on Debian 13, for every 64-bit Intel and AMD processor
SYSTEMS=(
    "rocky10   native    dnf     rocky10 alma10"
    "fedora    portable  dnf     fedora42 fedora45"
    "debian13  portable  apt     debian13"
    "ubuntu    portable  apt     ubuntu25.10 ubuntu26.04"
    "arch      portable  pacman  arch"
    "opensuse  portable  zypper  tumbleweed"
)

# What the app needs. The start script names these packages, and the tests install
# nothing else for the app.
DNF_PACKAGES="gtk4 libadwaita vte291-gtk4 libsecret openssh-clients"
APT_PACKAGES="libgtk-4-1 libadwaita-1-0 libvte-2.91-gtk4-0 libsecret-1-0 librsvg2-common openssh-client"
ZYPPER_PACKAGES="libgtk-4-1 libadwaita-1-0 libvte-2_91-0 libsecret-1-0 openssh-clients"
PACMAN_PACKAGES="gtk4 libadwaita vte4 libsecret openssh"

# x86-64-v3, as /proc/cpuinfo names its features.
NATIVE_CPU_FLAGS="avx avx2 bmi1 bmi2 f16c fma abm movbe"

# property KEY: a value from app.properties.
property() { sed -n "s/^[[:space:]]*$1[[:space:]]*=[[:space:]]*//p" app.properties | sed 's/[[:space:]]*$//'; }

# The README.txt of the archives, which is written by hand.
README_TEXT=docs/mXterm-README.txt

# archive_name SYSTEM: without a folder.
archive_name() { echo "$(property APP_COMPILE_NAME)-$(property APP_VERSION)-$1-x86_64.tar.gz"; }
