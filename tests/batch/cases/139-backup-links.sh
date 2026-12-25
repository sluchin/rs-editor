printf 'old\n' > real.txt
ln -s real.txt link.txt
printf 'old\n' > a.txt
ln a.txt hard.txt
