set -eu
mkdir -p media
for n in galaxy shadowmap lights_physical batch;do
 case "$n" in
 galaxy) src=hero/webgpu_tsl_galaxy-%d.png;filter="crop=800:306:0:96,scale=760:290";;
 batch) src=frames/batch-%d.png;filter="scale=288:180";;
 *) src=hero/webgpu_$n-%d.png;filter="scale=288:180";;
 esac
 ffmpeg -loglevel error -y -framerate 18 -i "$src" -t 3 -vf "trim=duration=3,fps=10,$filter,format=rgb24,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=3:diff_mode=rectangle" -loop 0 "media/$n.gif"
done
