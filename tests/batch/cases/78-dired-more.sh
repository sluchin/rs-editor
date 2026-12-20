for i in 1 2 3 4 5; do printf "v$i" > "sub/a.txt.~$i~"; done
printf a > sub/f1.c
printf b > sub/f2.c
printf c > sub/ALPHA
printf d > sub/g.txt
printf zz | gzip -n > sub/z.txt.gz
