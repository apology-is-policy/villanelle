0000000000000000 <c_lower>:
   0:	mov    rax,QWORD PTR [rdi+0x8]
   4:	test   rax,rax
   7:	je     27 <c_lower+0x27>
   9:	mov    rcx,QWORD PTR [rdi]
   c:	mov    esi,DWORD PTR [rsi]
   e:	cmp    rax,0x1
  12:	jne    2d <c_lower+0x2d>
  14:	xor    edi,edi
  16:	mov    rax,rdi
  19:	shl    rax,0x5
  1d:	cmp    DWORD PTR [rcx+rax*1],esi
  20:	adc    rdi,0x0
  24:	mov    rax,rdi
  27:	mov    QWORD PTR [rdx],rax
  2a:	xor    eax,eax
  2c:	ret
  2d:	xor    r8d,r8d
  30:	jmp    4c <c_lower+0x4c>
  32:	data16 data16 data16 data16 cs nop WORD PTR [rax+rax*1+0x0]
  40:	sub    rax,r9
  43:	mov    r8,rdi
  46:	cmp    rax,0x1
  4a:	jbe    16 <c_lower+0x16>
  4c:	mov    r9,rax
  4f:	shr    r9,1
  52:	lea    rdi,[r9+r8*1]
  56:	mov    r10,rdi
  59:	shl    r10,0x5
  5d:	cmp    DWORD PTR [rcx+r10*1],esi
  61:	jb     40 <c_lower+0x40>
  63:	mov    rdi,r8
  66:	jmp    40 <c_lower+0x40>
  68:	nop    DWORD PTR [rax+rax*1+0x0]
0000000000000070 <c_upper>:
  70:	mov    rax,QWORD PTR [rdi+0x8]
  74:	test   rax,rax
  77:	je     97 <c_upper+0x27>
  79:	mov    rcx,QWORD PTR [rdi]
  7c:	mov    esi,DWORD PTR [rsi]
  7e:	xor    edi,edi
  80:	cmp    rax,0x1
  84:	jne    a9 <c_upper+0x39>
  86:	mov    rax,rdi
  89:	shl    rax,0x5
  8d:	cmp    esi,DWORD PTR [rcx+rax*1]
  90:	sbb    rdi,0xffffffffffffffff
  94:	mov    rax,rdi
  97:	mov    QWORD PTR [rdx],rax
  9a:	xor    eax,eax
  9c:	ret
  9d:	nop    DWORD PTR [rax]
  a0:	sub    rax,r8
  a3:	cmp    rax,0x1
  a7:	jbe    86 <c_upper+0x16>
  a9:	mov    r8,rax
  ac:	shr    r8,1
  af:	lea    r9,[r8+rdi*1]
  b3:	mov    r10,r9
  b6:	shl    r10,0x5
  ba:	cmp    DWORD PTR [rcx+r10*1],esi
  be:	ja     a0 <c_upper+0x30>
  c0:	mov    rdi,r9
  c3:	jmp    a0 <c_upper+0x30>
  c5:	data16 cs nop WORD PTR [rax+rax*1+0x0]
00000000000000d0 <c_first>:
  d0:	push   r14
  d2:	push   rbx
  d3:	mov    rax,QWORD PTR [rdi]
  d6:	mov    rdi,QWORD PTR [rdi+0x8]
  da:	mov    esi,DWORD PTR [rsi]
  dc:	mov    r9,rdi
  df:	test   rdi,rdi
  e2:	je     fc <c_first+0x2c>
  e4:	cmp    rdi,0x1
  e8:	jne    128 <c_first+0x58>
  ea:	xor    r9d,r9d
  ed:	mov    r10,r9
  f0:	shl    r10,0x5
  f4:	cmp    DWORD PTR [rax+r10*1],esi
  f8:	adc    r9,0x0
  fc:	cmp    r9,rdi
  ff:	jae    11c <c_first+0x4c>
 101:	mov    rdi,r9
 104:	shl    rdi,0x5
 108:	cmp    DWORD PTR [rax+rdi*1],esi
 10b:	jne    11c <c_first+0x4c>
 10d:	add    rax,rdi
 110:	mov    QWORD PTR [rdx],r9
 113:	mov    QWORD PTR [rcx],rax
 116:	xor    eax,eax
 118:	pop    rbx
 119:	pop    r14
 11b:	ret
 11c:	mov    QWORD PTR [r8],r9
 11f:	mov    eax,0x1
 124:	pop    rbx
 125:	pop    r14
 127:	ret
 128:	xor    r11d,r11d
 12b:	mov    r10,rdi
 12e:	jmp    13c <c_first+0x6c>
 130:	sub    r10,rbx
 133:	mov    r11,r9
 136:	cmp    r10,0x1
 13a:	jbe    ed <c_first+0x1d>
 13c:	mov    rbx,r10
 13f:	shr    rbx,1
 142:	lea    r9,[rbx+r11*1]
 146:	mov    r14,r9
 149:	shl    r14,0x5
 14d:	cmp    DWORD PTR [rax+r14*1],esi
 151:	jb     130 <c_first+0x60>
 153:	mov    r9,r11
 156:	jmp    130 <c_first+0x60>
