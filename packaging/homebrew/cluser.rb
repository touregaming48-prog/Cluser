cask "cluser" do
  version "1.0.0"
  sha256 :no_check

  url "https://github.com/touregaming48-prog/Cluser/releases/download/v#{version}/Cluser_#{version}_aarch64.dmg"
  name "Cluser"
  desc "Zero-screenshot MCP desktop engine in Rust for macOS & Windows"
  homepage "https://github.com/touregaming48-prog/Cluser"

  depends_on arch: :arm64
  depends_on macos: ">= :sonoma"

  app "Cluser.app"

  postflight do
    system_command "/usr/bin/xattr",
                   args: ["-cr", "#{appdir}/Cluser.app"],
                   sudo: false
  end

  zap trash: [
    "~/Library/Application Support/com.cluser.desktop",
    "~/Library/Caches/com.cluser.desktop",
    "~/.cluser",
  ]
end
