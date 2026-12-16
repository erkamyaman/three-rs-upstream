import math
N=300
with open('terrain.obj','w') as o:
 for j in range(N+1):
  for i in range(N+1):
   x,z=i/18,j/18
   y=12*math.cos(x)*math.sin(z)
   a,b=2/3*math.sin(x)*math.sin(z),-2/3*math.cos(x)*math.cos(z)
   l=math.sqrt(a*a+b*b+1)
   o.write(f'v {i} {y:.6f} {j}\nvt {i/N:.6f} {j/N:.6f}\nvn {a/l:.6f} {1/l:.6f} {b/l:.6f}\n')
 for j in range(N):
  for i in range(N):
   k=j*(N+1)+i+1
   o.write('f '+' '.join(f'{v}/{v}/{v}' for v in (k,k+N+1,k+N+2,k+1))+'\n')
