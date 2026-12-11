0000000000000130 <vn2_call_lower>:
 130:	mov    rax,QWORD PTR [rdi+0x8]
 134:	xor    ecx,ecx
 136:	test   rax,rax
 139:	je     199 <vn2_call_lower+0x69>
 13b:	push   rbx
 13c:	mov    rdi,QWORD PTR [rdi]
 13f:	mov    r8d,DWORD PTR [rsi]
 142:	xor    esi,esi
 144:	jmp    15c <vn2_call_lower+0x2c>
 146:	cs nop WORD PTR [rax+rax*1+0x0]
 150:	cmp    rax,0x1
 154:	je     1a1 <vn2_call_lower+0x71>
 156:	sub    rax,r9
 159:	mov    rsi,r10
 15c:	mov    r9,rax
 15f:	shr    r9,1
 162:	lea    r10,[rsi+r9*1]
 166:	mov    r11,r10
 169:	shl    r11,0x5
 16d:	mov    ebx,DWORD PTR [rdi+r11*1]
 171:	xor    r11d,r11d
 174:	cmp    ebx,r8d
 177:	setne  r11b
 17b:	inc    r11d
 17e:	cmp    ebx,r8d
 181:	cmovb  r11d,ecx
 185:	test   r11d,r11d
 188:	je     150 <vn2_call_lower+0x20>
 18a:	cmp    r11d,0x1
 18e:	mov    r10,rsi
 191:	cmp    rax,0x1
 195:	jne    156 <vn2_call_lower+0x26>
 197:	jmp    1a4 <vn2_call_lower+0x74>
 199:	xor    esi,esi
 19b:	mov    QWORD PTR [rdx],rsi
 19e:	xor    eax,eax
 1a0:	ret
 1a1:	inc    rsi
 1a4:	pop    rbx
 1a5:	mov    QWORD PTR [rdx],rsi
 1a8:	xor    eax,eax
 1aa:	ret
 1ab:	nop    DWORD PTR [rax+rax*1+0x0]
00000000000001b0 <vn2_call_upper>:
 1b0:	mov    rax,QWORD PTR [rdi+0x8]
 1b4:	test   rax,rax
 1b7:	je     205 <vn2_call_upper+0x55>
 1b9:	mov    rdi,QWORD PTR [rdi]
 1bc:	mov    esi,DWORD PTR [rsi]
 1be:	xor    ecx,ecx
 1c0:	jmp    1df <vn2_call_upper+0x2f>
 1c2:	data16 data16 data16 data16 cs nop WORD PTR [rax+rax*1+0x0]
 1d0:	mov    r9,rcx
 1d3:	cmp    rax,0x1
 1d7:	je     1ff <vn2_call_upper+0x4f>
 1d9:	sub    rax,r8
 1dc:	mov    rcx,r9
 1df:	mov    r8,rax
 1e2:	shr    r8,1
 1e5:	lea    r9,[rcx+r8*1]
 1e9:	mov    r10,r9
 1ec:	shl    r10,0x5
 1f0:	cmp    DWORD PTR [rdi+r10*1],esi
 1f4:	ja     1d0 <vn2_call_upper+0x20>
 1f6:	cmp    rax,0x1
 1fa:	jne    1d9 <vn2_call_upper+0x29>
 1fc:	inc    rcx
 1ff:	mov    QWORD PTR [rdx],rcx
 202:	xor    eax,eax
 204:	ret
 205:	xor    ecx,ecx
 207:	mov    QWORD PTR [rdx],rcx
 20a:	xor    eax,eax
 20c:	ret
 20d:	nop    DWORD PTR [rax]
0000000000000210 <vn2_call_first>:
 210:	push   rbp
 211:	push   r15
 213:	push   r14
 215:	push   r12
 217:	push   rbx
 218:	mov    rax,QWORD PTR [rdi]
 21b:	mov    rdi,QWORD PTR [rdi+0x8]
 21f:	xor    r10d,r10d
 222:	test   rdi,rdi
 225:	je     285 <vn2_call_first+0x75>
 227:	mov    r11d,DWORD PTR [rsi]
 22a:	mov    rbx,rdi
 22d:	xor    r9d,r9d
 230:	jmp    24c <vn2_call_first+0x3c>
 232:	data16 data16 data16 data16 cs nop WORD PTR [rax+rax*1+0x0]
 240:	cmp    rbx,0x1
 244:	je     2af <vn2_call_first+0x9f>
 246:	sub    rbx,r14
 249:	mov    r9,r15
 24c:	mov    r14,rbx
 24f:	shr    r14,1
 252:	lea    r15,[r9+r14*1]
 256:	mov    r12,r15
 259:	shl    r12,0x5
 25d:	mov    r12d,DWORD PTR [rax+r12*1]
 261:	xor    ebp,ebp
 263:	cmp    r12d,r11d
 266:	setne  bpl
 26a:	inc    ebp
 26c:	cmp    r12d,r11d
 26f:	cmovb  ebp,r10d
 273:	test   ebp,ebp
 275:	je     240 <vn2_call_first+0x30>
 277:	cmp    ebp,0x1
 27a:	mov    r15,r9
 27d:	cmp    rbx,0x1
 281:	jne    246 <vn2_call_first+0x36>
 283:	jmp    288 <vn2_call_first+0x78>
 285:	xor    r9d,r9d
 288:	cmp    r9,rdi
 28b:	je     2b7 <vn2_call_first+0xa7>
 28d:	mov    rdi,r9
 290:	shl    rdi,0x5
 294:	mov    r10d,DWORD PTR [rax+rdi*1]
 298:	cmp    r10d,DWORD PTR [rsi]
 29b:	jne    2aa <vn2_call_first+0x9a>
 29d:	add    rax,rdi
 2a0:	mov    QWORD PTR [rdx],r9
 2a3:	mov    QWORD PTR [rcx],rax
 2a6:	xor    eax,eax
 2a8:	jmp    2bf <vn2_call_first+0xaf>
 2aa:	mov    rdi,r9
 2ad:	jmp    2b7 <vn2_call_first+0xa7>
 2af:	inc    r9
 2b2:	cmp    r9,rdi
 2b5:	jne    28d <vn2_call_first+0x7d>
 2b7:	mov    QWORD PTR [r8],rdi
 2ba:	mov    eax,0x1
 2bf:	pop    rbx
 2c0:	pop    r12
 2c2:	pop    r14
 2c4:	pop    r15
 2c6:	pop    rbp
 2c7:	ret
 2c8:	nop    DWORD PTR [rax+rax*1+0x0]
