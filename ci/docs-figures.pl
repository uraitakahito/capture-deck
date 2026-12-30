#!/usr/bin/env perl
# 作った本（docs/book/）の図の印を、Archify で描いた SVG（docs/figures/<名>.svg）に差し替える。pagetray の本と同じ形（横を整える所は、この本で足した）。
# ci/docs-build.sh が、2 冊を作った後に、docs/ の中で呼ぶ。
#   章に書く印: <figure data-archify="<名>"></figure>（英語の章は、英語の図の名 <名>-en を書く）
#   埋めた形: <figure class="archify-figure"><svg …>…</svg></figure>（色は docs/theme/site.css が本の色に結ぶ）
#   埋める時に、やりとりの図の横を整える（fit_sequence）。commit した SVG は、roster figure svg が描いたまま。
# 落ちる時: 印の SVG が無い・SVG の頭の注の hash が元（<名>.draft と <名>.json）の今の中身と違う（描き直し忘れ）・
# 差し替えられない印が残った・どの章にも出ていない SVG が在る。CI は Archify を取りに行かない（commit した SVG を埋めるだけ）。
# 元の書き方と描き直し方は、docs/src/development.md の「この本を直す」の「図」。
use strict;
use warnings;
use Digest::SHA qw(sha256_hex);

# file を、byte のまま読む（字に直さない。印も SVG の決まった所も ASCII なので、byte のまま差し替えられる）。
sub slurp {
    my ($path) = @_;
    open(my $in, '<:raw', $path) or die "$path を読めない: $!\n";
    local $/;
    my $bytes = <$in>;
    close($in);
    return $bytes;
}

# 本の文の幅（px。theme/site.css の --content-max-width）。やりとりの図は、ここまで広げる。
my $COLUMN = 860;
# roster がやりとりの図に描く、注の字の大きさ（SVG の単位）と、画面で割らせない大きさ（px）。
my $NOTE = 10;
my $LEAST_NOTE = 11;

# やりとりの図（区切りの枠が在る図）の横を整え、文の幅まで広げる。ほかの図は、そのまま返す。
#   - 枠を右へ広げる: Archify は、枠の右の端（描く幅 − 48）を、右の端の相手の箱（描く幅 − 40）より内に置く。左と同じだけ、箱の外に出す。
#   - 左右の空きを切る: 切った分、同じ幅でも字が大きく映る。
sub fit_sequence {
    my ($svg, $path) = @_;
    my $frame = qr/<rect [^>]*data-composition-frame-kind="segment"[^>]*>/;
    my @frames = map { [/ x="([0-9.]+)"/, / width="([0-9.]+)"/] } $svg =~ /$frame/g or return $svg;
    my @boxes = map { [/ x="([0-9.]+)"/, / width="([0-9.]+)"/] } $svg =~ /<g [^>]*data-node-id="[^>]*>(?:(?!<\/g>).)*?(<rect [^>]*>)/gs;
    @boxes && !(grep { @$_ != 2 } @frames, @boxes) or die "docs/$path の、枠か箱の場所を読めない\n";
    my ($left) = sort { $a <=> $b } map { $_->[0] } @frames;
    my ($right) = sort { $b <=> $a } map { $_->[0] + $_->[1] } @frames;
    my ($box_left) = sort { $a <=> $b } map { $_->[0] } @boxes;
    my ($box_right) = sort { $b <=> $a } map { $_->[0] + $_->[1] } @boxes;
    my $wider = $box_right + ($box_left - $left) - $right;
    $svg =~ s{($frame)}{ my $rect = $1; $rect =~ s/( width=")([0-9.]+)/$1 . ($2 + $wider)/e; $rect }ge;
    # 枠の線が切れないよう、外に 2 だけ残す。
    my $width = $right + $wider - $left + 4;
    $svg =~ s{^(<svg [^>]*viewBox=")[-0-9.]+( [-0-9.]+ )[0-9.]+}{$1 . ($left - 2) . $2 . $width}e or die "docs/$path の viewBox を読めない\n";
    # 狭い画面では、注の字が読める大きさより縮めない（横に送る）。
    $svg =~ s{^(<svg [^>]*)max-width:\d+px}{sprintf('%smax-width:%dpx;min-width:%dpx', $1, $COLUMN, $width * $LEAST_NOTE / $NOTE)}e or die "docs/$path の max-width を読めない\n";
    return $svg;
}

# 名の図の SVG を読み、頭の注の hash が元の file と合うかを見て、本に埋める形にして返す。
my %figures;
my %used;
sub figure {
    my ($name, $lang) = @_;
    $used{$name} = 1;
    return $figures{"$name $lang"} //= do {
        my $path = "figures/$name.svg";
        -f $path or die "図の印 data-archify=\"$name\" の SVG（docs/$path）が無い\n";
        my $svg = slurp($path);
        $svg =~ s/\s+\z//;
        # 頭の注「元: <file の名…> sha256:<hash>」は roster figure svg が書く。hash は、file の名の順に「名・改行・中身・改行」をつないだ物から取る。
        my ($names, $hash) = $svg =~ /<!-- \xE5\x85\x83: ([A-Za-z0-9 ._-]+) sha256:([0-9a-f]{64}) -->/
            or die "docs/$path に、元の file の注（sha256）が無い（roster figure svg で描いた物を置く）\n";
        my $now = sha256_hex(join('', map { "$_\n" . slurp("figures/$_") . "\n" } split(/ /, $names)));
        $now eq $hash or die "docs/$path が、元（$names）より古い。roster figure svg で描き直して、元と一緒に commit する\n";
        $svg = fit_sequence($svg, $path);
        # 根の svg だけを直す: 英語の本では lang を en に。やりとりでない図は、字が 9px を割らない幅（描く幅の 0.9 倍）より縮めない（狭い画面では横に送る）。
        $svg =~ s{^(<svg\b[^>]*>)}{
            my $root = $1;
            $root =~ s/ lang="ja"/ lang="$lang"/;
            $root =~ s/max-width:(\d+)px"/sprintf('max-width:%dpx;min-width:%dpx"', $1, int($1 * 0.9))/e;
            $root;
        }e or die "docs/$path が <svg で始まらない\n";
        "<figure class=\"archify-figure\">$svg</figure>";
    };
}

my $count = 0;
for my $book (['book', 'ja'], ['book/en', 'en']) {
    my ($dir, $lang) = @$book;
    for my $page (glob("$dir/*.html")) {
        my $html = slurp($page);
        my $found = ($html =~ s{<figure\s+data-archify=["']?([a-z0-9-]+)["']?\s*>\s*</figure>}{figure($1, $lang)}ge);
        $html !~ /<figure\b[^>]*\bdata-archify=/ or die "$page に、差し替えられない図の印が残った（印は <figure data-archify=\"<名>\"></figure> の 1 行で書く）\n";
        next unless $found;
        open(my $out, '>:raw', $page) or die "$page に書けない: $!\n";
        print {$out} $html;
        close($out) or die "$page に書けない: $!\n";
        $count += $found;
    }
}
# 印が本に出なかった時（章から消した・mdbook が落とした）に、図が黙って消えないように。
for my $path (glob('figures/*.svg')) {
    my ($name) = $path =~ m{([^/]+)\.svg\z};
    $used{$name} or die "docs/$path が、どの章にも出ていない（章に印を書くか、図を消す）\n";
}
print "図（Archify）を $count か所に埋めた\n";
