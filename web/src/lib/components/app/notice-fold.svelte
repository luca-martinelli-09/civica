<script lang="ts">
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import RichText from '#lib/components/app/rich-text.svelte';
	import { m } from '#lib/paraglide/messages.js';

	/** Un'informativa da leggere prima di accettarla: il titolo e il testo, che si apre toccandolo. */
	let { title, body }: { title: string; body: string } = $props();
</script>

<details class="group">
	<summary
		class="flex min-h-11 cursor-pointer list-none items-center gap-3 rounded-sm outline-none focus-visible:ring-[3px] focus-visible:ring-ring [&::-webkit-details-marker]:hidden"
	>
		<span class="flex min-w-0 flex-1 flex-col">
			<span class="font-medium">{title}</span>
			<span class="text-sm text-primary">{m.portal_data_notice_read()}</span>
		</span>
		<ChevronDownIcon
			class="size-4 shrink-0 text-muted-foreground transition-transform group-open:rotate-180"
			aria-hidden="true"
		/>
	</summary>
	<RichText html={body} class="mt-2 text-muted-foreground" />
</details>
