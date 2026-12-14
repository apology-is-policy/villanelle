	.text
	.file	"select.ll"
	.globl	vn2_call_lower_bound            # -- Begin function vn2_call_lower_bound
	.p2align	4, 0x90
	.type	vn2_call_lower_bound,@function
vn2_call_lower_bound:                   # @vn2_call_lower_bound
# %bb.0:                                # %entry
	movq	8(%rdi), %rax
	testq	%rax, %rax
	je	.LBB0_4
# %bb.1:                                # %entry
	movq	(%rdi), %rcx
	xorl	%edi, %edi
	cmpq	$1, %rax
	je	.LBB0_3
	.p2align	4, 0x90
.LBB0_5:                                # %b1_s4.i
                                        # =>This Inner Loop Header: Depth=1
	movq	%rax, %r8
	shrq	%r8
	leaq	(%r8,%rdi), %r9
	cmpl	%esi, (%rcx,%r9,4)
	cmovbq	%r9, %rdi
	subq	%r8, %rax
	cmpq	$1, %rax
	jne	.LBB0_5
.LBB0_3:                                # %and_rhs_0.i
	cmpl	%esi, (%rcx,%rdi,4)
	adcq	$0, %rdi
	movq	%rdi, %rax
.LBB0_4:                                # %vn2_ctrl_0.exit
	movq	%rax, (%rdx)
	xorl	%eax, %eax
	retq
.Lfunc_end0:
	.size	vn2_call_lower_bound, .Lfunc_end0-vn2_call_lower_bound
                                        # -- End function
	.globl	vn2_call_upper_bound            # -- Begin function vn2_call_upper_bound
	.p2align	4, 0x90
	.type	vn2_call_upper_bound,@function
vn2_call_upper_bound:                   # @vn2_call_upper_bound
# %bb.0:                                # %entry
	movq	8(%rdi), %rax
	testq	%rax, %rax
	je	.LBB1_4
# %bb.1:                                # %entry
	movq	(%rdi), %rcx
	cmpq	$1, %rax
	jne	.LBB1_5
# %bb.2:
	xorl	%edi, %edi
	jmp	.LBB1_3
.LBB1_5:                                # %b1_s4.i.preheader
	xorl	%r8d, %r8d
	.p2align	4, 0x90
.LBB1_6:                                # %b1_s4.i
                                        # =>This Inner Loop Header: Depth=1
	movq	%rax, %r9
	shrq	%r9
	leaq	(%r9,%r8), %rdi
	cmpl	%esi, (%rcx,%rdi,4)
	cmovaq	%r8, %rdi
	subq	%r9, %rax
	movq	%rdi, %r8
	cmpq	$1, %rax
	jne	.LBB1_6
.LBB1_3:                                # %and_rhs_0.i
	cmpl	(%rcx,%rdi,4), %esi
	sbbq	$-1, %rdi
	movq	%rdi, %rax
.LBB1_4:                                # %vn2_ctrl_1.exit
	movq	%rax, (%rdx)
	xorl	%eax, %eax
	retq
.Lfunc_end1:
	.size	vn2_call_upper_bound, .Lfunc_end1-vn2_call_upper_bound
                                        # -- End function
	.globl	vn2_call_first_equal            # -- Begin function vn2_call_first_equal
	.p2align	4, 0x90
	.type	vn2_call_first_equal,@function
vn2_call_first_equal:                   # @vn2_call_first_equal
# %bb.0:                                # %entry
	pushq	%rbx
	movq	(%rdi), %rax
	movq	8(%rdi), %rdi
	movq	%rdi, %r9
	testq	%rdi, %rdi
	je	.LBB2_3
# %bb.1:                                # %entry
	xorl	%r9d, %r9d
	cmpq	$1, %rdi
	je	.LBB2_2
# %bb.5:                                # %b1_s4.i.i.preheader
	movq	%rdi, %r10
	.p2align	4, 0x90
.LBB2_6:                                # %b1_s4.i.i
                                        # =>This Inner Loop Header: Depth=1
	movq	%r10, %r11
	shrq	%r11
	leaq	(%r11,%r9), %rbx
	cmpl	%esi, (%rax,%rbx,4)
	cmovbq	%rbx, %r9
	subq	%r11, %r10
	cmpq	$1, %r10
	jne	.LBB2_6
.LBB2_2:                                # %and_rhs_0.i.i
	cmpl	%esi, (%rax,%r9,4)
	adcq	$0, %r9
.LBB2_3:                                # %vn2_ctrl_0.exit.i
	cmpq	%rdi, %r9
	jne	.LBB2_7
# %bb.4:                                # %b0_run2.i
	movq	%rdi, (%r8)
	movl	$1, %eax
	popq	%rbx
	retq
.LBB2_7:                                # %b0_s3.i
	cmpl	%esi, (%rax,%r9,4)
	jne	.LBB2_9
# %bb.8:                                # %b0_run4.i
	leaq	(%rax,%r9,4), %rax
	movq	%r9, (%rdx)
	movq	%rax, (%rcx)
	xorl	%eax, %eax
	popq	%rbx
	retq
.LBB2_9:                                # %b0_s5.i
	movq	%r9, (%r8)
	movl	$1, %eax
	popq	%rbx
	retq
.Lfunc_end2:
	.size	vn2_call_first_equal, .Lfunc_end2-vn2_call_first_equal
                                        # -- End function
	.globl	vn2_call_library_lower_bound    # -- Begin function vn2_call_library_lower_bound
	.p2align	4, 0x90
	.type	vn2_call_library_lower_bound,@function
vn2_call_library_lower_bound:           # @vn2_call_library_lower_bound
# %bb.0:                                # %entry
	movq	(%rdi), %rax
	movq	8(%rdi), %rcx
	xorl	%edi, %edi
	.p2align	4, 0x90
.LBB3_1:                                # %b1_entry.i
                                        # =>This Inner Loop Header: Depth=1
	testq	%rcx, %rcx
	je	.LBB3_4
# %bb.2:                                # %b1_s2.i
                                        #   in Loop: Header=BB3_1 Depth=1
	movq	%rcx, %r8
	shrq	%rcx
	leaq	(%rcx,%rdi), %r9
	cmpl	%esi, (%rax,%r9,4)
	jae	.LBB3_1
# %bb.3:                                # %b1_run5.i
                                        #   in Loop: Header=BB3_1 Depth=1
	incq	%r9
	notq	%rcx
	addq	%r8, %rcx
	movq	%r9, %rdi
	jmp	.LBB3_1
.LBB3_4:                                # %vn2_ctrl_3.exit
	movq	%rdi, (%rdx)
	xorl	%eax, %eax
	retq
.Lfunc_end3:
	.size	vn2_call_library_lower_bound, .Lfunc_end3-vn2_call_library_lower_bound
                                        # -- End function
	.section	".note.GNU-stack","",@progbits
	.addrsig
