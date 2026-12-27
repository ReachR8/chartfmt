class Chartfmt < Formula
  desc "Format Helm charts while preserving template expressions and YAML values"
  homepage "https://github.com/ReachR8/chartfmt"
  version "1.2.0"
  license "Apache-2.0"

  on_macos do
    on_arm do
      url "https://github.com/ReachR8/chartfmt/releases/download/v#{version}/chartfmt-macos-arm64", using: :nounzip
      sha256 "b3c173d25c118ef1eadb45878219dd822b5c3c6161d30603aa04afd1b7a38303"
    end

    on_intel do
      url "https://github.com/ReachR8/chartfmt/releases/download/v#{version}/chartfmt-macos-x86_64", using: :nounzip
      sha256 "90b47ad1e34e87e6ef0ddb07c98f0813c94cace451eb0e1fac1885df07b71f6d"
    end
  end

  on_linux do
    url "https://github.com/ReachR8/chartfmt/releases/download/v#{version}/chartfmt-linux-x86_64", using: :nounzip
    sha256 "67d517ecfdd0eccead76d272df60c49ad6713303ba1fe2254113302158b008fc"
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
