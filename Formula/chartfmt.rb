class Chartfmt < Formula
  desc "Format Helm charts while preserving template expressions and YAML values"
  homepage "https://github.com/ReachR8/chartfmt"
  version "1.1.2"
  license "Apache-2.0"

  on_macos do
    on_arm do
      url "https://github.com/ReachR8/chartfmt/releases/download/v#{version}/chartfmt-macos-arm64", using: :nounzip
      sha256 "77613e68975199ebfe13d6c75aa38ac374c76c017014f68dab000b115e184184"
    end

    on_intel do
      url "https://github.com/ReachR8/chartfmt/releases/download/v#{version}/chartfmt-macos-x86_64", using: :nounzip
      sha256 "010c85cf03d8a7d12a7af466e8ccf17affaee50cb2714138d3eee4b49f7dd3eb"
    end
  end

  on_linux do
    url "https://github.com/ReachR8/chartfmt/releases/download/v#{version}/chartfmt-linux-x86_64", using: :nounzip
    sha256 "6da543eefbd443863cb29a5e9774d19e18d72e47906a8b026033240a3f608563"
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
