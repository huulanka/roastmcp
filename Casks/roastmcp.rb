cask "roastmcp" do
  version "1.34.0"
  sha256 "e49e7ee5421a57ddab8f4d6ad5323e8edcc490a1fb30fef846c616c136e926fc"

  url "https://github.com/huulanka/roastmcp/releases/download/v#{version}/RoastMCP_#{version}_aarch64.dmg"
  name "RoastMCP"
  desc "Coffee roasting software with an AI interface (MCP)"
  homepage "https://github.com/huulanka/roastmcp"

  # Apple Silicon only: the bundle is built for aarch64.
  depends_on arch: :arm64
  depends_on macos: :sonoma

  app "RoastMCP.app"

  zap trash: [
    "~/Library/Application Support/com.andreasbauer.roastmcp",
    "~/Library/Logs/com.andreasbauer.roastmcp",
    "~/Library/Saved Application State/com.andreasbauer.roastmcp.savedState",
  ]

  caveats <<~EOS
    One more step, and it is not optional:

      xattr -dr com.apple.quarantine /Applications/RoastMCP.app

    This build is ad-hoc signed, not notarised, so Gatekeeper refuses it
    until the quarantine attribute is gone. Run the line again after every
    upgrade. macOS may ask again for permissions (for example the
    microphone for first-crack detection) after an upgrade.

    Your data lives in ~/Library/Application Support/com.andreasbauer.roastmcp
    and is not touched by upgrades. Set a backup folder in Settings.
  EOS
end
