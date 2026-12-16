set -eu
node compose.mjs
for n in cloth terrain batch;do
 ffmpeg -loglevel error -y -i "media/$n.mp4" -vf "fps=12,scale=704:594:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=3:diff_mode=rectangle" -loop 0 "media/$n.gif"
done
