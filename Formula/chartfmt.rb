class Chartfmt < Formula
  desc "Format Helm charts while preserving template expressions and YAML values"
  homepage "https://github.com/ReachR8/chartfmt"
  version "1.1.0"
  license "Apache-2.0"

  on_macos do
    on_arm do
      url "https://github.com/ReachR8/chartfmt/releases/download/v#{version}/chartfmt-macos-arm64", using: :nounzip
      sha256 "4f0011d8feef43def6edfdcc1f9da3729d8d8833e77c2b2b7f55b6d48383c449"
    end

    on_intel do
      url "https://github.com/ReachR8/chartfmt/releases/download/v#{version}/chartfmt-macos-x86_64", using: :nounzip
      sha256 "614fcdf67e7efa8a98e9e51c7b262aaa9de9b3fe4cce5f743f13faefaf464885"
    end
  end

  on_linux do
    url "https://github.com/ReachR8/chartfmt/releases/download/v#{version}/chartfmt-linux-x86_64", using: :nounzip
    sha256 "18659bd8f2bf31ae0ba392f4fa54342944b2b8ca7bf13338ef72a7bd25da201a"
    depends_on arch: :x86_64
  end

  def install
    bin.install Dir["chartfmt-*"].fetch(0) => "chartfmt"
  end

  test do
    assert_equal "chartfmt #{version}", shell_output("#{bin}/chartfmt --version").strip
    assert_equal "kind: Pod\n", pipe_output("#{bin}/chartfmt -", "kind:    Pod\n", 0)
  end
end
