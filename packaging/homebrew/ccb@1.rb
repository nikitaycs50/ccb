# Pinned 1.x formula (DISTRIBUTION.md §4.1). Copy to Formula/ccb@1.rb in the tap.
class CcbAT1 < Formula
  desc "Backup and restore Cursor context storage"
  homepage "https://github.com/nikitaycs50/ccb"
  version "1.1.2"
  license "MIT"

  keg_only :versioned_formula

  on_macos do
    on_arm do
      url "https://github.com/nikitaycs50/ccb/releases/download/v1.1.2/ccb-darwin-arm64"
      sha256 "4128eae0b74d7427abb0638074e1397b35ef8bdb6de019db85bf5547692575d1"
    end
    on_intel do
      url "https://github.com/nikitaycs50/ccb/releases/download/v1.1.2/ccb-darwin-amd64"
      sha256 "4704da0bf6ae81de247e91354030ef383fb7978adaef4352db5654c1a2107b2a"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/nikitaycs50/ccb/releases/download/v1.1.2/ccb-linux-arm64"
      sha256 "721c61b3057b5b5ad625cd54233b2ab56b66d7663f27cb94a49c4c4451bda71f"
    end
    on_intel do
      url "https://github.com/nikitaycs50/ccb/releases/download/v1.1.2/ccb-linux-amd64"
      sha256 "a514c809e732e55b6d8a8ed9cb4e76b0fff00d00703fb7e1c9de47d01d90e931"
    end
  end

  def install
    bin.install Dir["ccb-*"].first => "ccb"
  end

  def caveats
    <<~EOS
      ccb@1 is the 1.x line (Cursor only), kept for 12 months after 2.0.0.
      Run it as:   $(brew --prefix ccb@1)/bin/ccb
      Or link it:  brew unlink ccb && brew link --force ccb@1
      ccb 2.x reads 1.x backups: ccb grok list|verify|restore <zip>
    EOS
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/ccb version")
  end
end
