0000000000000130 <vn2_call_lower>:
 130:	mov    rcx,QWORD PTR [rdi+0x8]
 134:	test   rcx,rcx
 137:	je     157 <vn2_call_lower+0x27>
 139:	mov    rax,QWORD PTR [rdi]
 13c:	cmp    rcx,0x1
 140:	jne    15d <vn2_call_lower+0x2d>
 142:	mov    esi,DWORD PTR [rsi]
 144:	xor    edi,edi
 146:	mov    rcx,rdi
 149:	shl    rcx,0x5
 14d:	cmp    DWORD PTR [rax+rcx*1],esi
 150:	adc    rdi,0x0
 154:	mov    rcx,rdi
 157:	mov    QWORD PTR [rdx],rcx
 15a:	xor    eax,eax
 15c:	ret
 15d:	mov    esi,DWORD PTR [rsi]
 15f:	xor    r8d,r8d
 162:	jmp    17c <vn2_call_lower+0x4c>
 164:	data16 data16 cs nop WORD PTR [rax+rax*1+0x0]
 170:	sub    rcx,r9
 173:	mov    r8,rdi
 176:	cmp    rcx,0x1
 17a:	je     146 <vn2_call_lower+0x16>
 17c:	mov    r9,rcx
 17f:	shr    r9,1
 182:	lea    rdi,[r9+r8*1]
 186:	mov    r10,rdi
 189:	shl    r10,0x5
 18d:	cmp    DWORD PTR [rax+r10*1],esi
 191:	jb     170 <vn2_call_lower+0x40>
 193:	mov    rdi,r8
 196:	jmp    170 <vn2_call_lower+0x40>
 198:	nop    DWORD PTR [rax+rax*1+0x0]
00000000000001a0 <vn2_call_upper>:
 1a0:	mov    rcx,QWORD PTR [rdi+0x8]
 1a4:	test   rcx,rcx
 1a7:	je     1c7 <vn2_call_upper+0x27>
 1a9:	mov    rax,QWORD PTR [rdi]
 1ac:	cmp    rcx,0x1
 1b0:	jne    1cd <vn2_call_upper+0x2d>
 1b2:	mov    esi,DWORD PTR [rsi]
 1b4:	xor    edi,edi
 1b6:	mov    rcx,rdi
 1b9:	shl    rcx,0x5
 1bd:	cmp    esi,DWORD PTR [rax+rcx*1]
 1c0:	sbb    rdi,0xffffffffffffffff
 1c4:	mov    rcx,rdi
 1c7:	mov    QWORD PTR [rdx],rcx
 1ca:	xor    eax,eax
 1cc:	ret
 1cd:	mov    esi,DWORD PTR [rsi]
 1cf:	xor    edi,edi
 1d1:	jmp    1e9 <vn2_call_upper+0x49>
 1d3:	data16 data16 data16 cs nop WORD PTR [rax+rax*1+0x0]
 1e0:	sub    rcx,r8
 1e3:	cmp    rcx,0x1
 1e7:	je     1b6 <vn2_call_upper+0x16>
 1e9:	mov    r8,rcx
 1ec:	shr    r8,1
 1ef:	lea    r9,[r8+rdi*1]
 1f3:	mov    r10,r9
 1f6:	shl    r10,0x5
 1fa:	cmp    DWORD PTR [rax+r10*1],esi
 1fe:	ja     1e0 <vn2_call_upper+0x40>
 200:	mov    rdi,r9
 203:	jmp    1e0 <vn2_call_upper+0x40>
 205:	data16 cs nop WORD PTR [rax+rax*1+0x0]
0000000000000210 <vn2_call_first>:
 210:	push   r15
 212:	push   r14
 214:	push   rbx
 215:	mov    rax,QWORD PTR [rdi]
 218:	mov    rdi,QWORD PTR [rdi+0x8]
 21c:	mov    r9,rdi
 21f:	test   rdi,rdi
 222:	je     23f <vn2_call_first+0x2f>
 224:	cmp    rdi,0x1
 228:	jne    265 <vn2_call_first+0x55>
 22a:	mov    r10d,DWORD PTR [rsi]
 22d:	xor    r9d,r9d
 230:	mov    r11,r9
 233:	shl    r11,0x5
 237:	cmp    DWORD PTR [rax+r11*1],r10d
 23b:	adc    r9,0x0
 23f:	cmp    r9,rdi
 242:	je     29b <vn2_call_first+0x8b>
 244:	mov    rdi,r9
 247:	shl    rdi,0x5
 24b:	mov    r10d,DWORD PTR [rax+rdi*1]
 24f:	cmp    r10d,DWORD PTR [rsi]
 252:	jne    298 <vn2_call_first+0x88>
 254:	add    rax,rdi
 257:	mov    QWORD PTR [rdx],r9
 25a:	mov    QWORD PTR [rcx],rax
 25d:	xor    eax,eax
 25f:	pop    rbx
 260:	pop    r14
 262:	pop    r15
 264:	ret
 265:	mov    r10d,DWORD PTR [rsi]
 268:	xor    ebx,ebx
 26a:	mov    r11,rdi
 26d:	jmp    27c <vn2_call_first+0x6c>
 26f:	nop
 270:	sub    r11,r14
 273:	mov    rbx,r9
 276:	cmp    r11,0x1
 27a:	je     230 <vn2_call_first+0x20>
 27c:	mov    r14,r11
 27f:	shr    r14,1
 282:	lea    r9,[r14+rbx*1]
 286:	mov    r15,r9
 289:	shl    r15,0x5
 28d:	cmp    DWORD PTR [rax+r15*1],r10d
 291:	jb     270 <vn2_call_first+0x60>
 293:	mov    r9,rbx
 296:	jmp    270 <vn2_call_first+0x60>
 298:	mov    rdi,r9
 29b:	mov    QWORD PTR [r8],rdi
 29e:	mov    eax,0x1
 2a3:	pop    rbx
 2a4:	pop    r14
 2a6:	pop    r15
 2a8:	ret
 2a9:	nop    DWORD PTR [rax+0x0]
