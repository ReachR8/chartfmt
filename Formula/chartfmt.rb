class Chartfmt < Formula
  desc "Format Helm charts while preserving template expressions and YAML values"
  homepage "https://github.com/ReachR8/chartfmt"
  version "1.1.1"
  license "Apache-2.0"

  on_macos do
    on_arm do
      url "https://github.com/ReachR8/chartfmt/releases/download/v#{version}/chartfmt-macos-arm64", using: :nounzip
      sha256 "84cc35427062ba4f720f1f83decd2066deb607148216d15dc21e018f65fa325b"
    end

    on_intel do
      url "https://github.com/ReachR8/chartfmt/releases/download/v#{version}/chartfmt-macos-x86_64", using: :nounzip
      sha256 "ce18a2d6cd0917b1e32ad676fa142250f65bc5d679fbd003e5c5560884bfccba"
    end
  end

  on_linux do
    url "https://github.com/ReachR8/chartfmt/releases/download/v#{version}/chartfmt-linux-x86_64", using: :nounzip
    sha256 "73b597318f2161c9adee3e4650b1208878d671bd1b63cd9aefce8a47c6afba7b"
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
