<script lang="ts">
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import type { Schemas } from '#lib/api.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import LetterPreview from './letter-preview.svelte';

	/** La lettera d'incarico emessa, da leggere, con la presa visione e il PDF. */
	let {
		open = $bindable(false),
		engagement
	}: { open?: boolean; engagement: Schemas['Engagement'] | null } = $props();
</script>

<Dialog.Root bind:open>
	<Dialog.Content class="max-h-[90svh] overflow-y-auto sm:max-w-lg lg:max-w-5xl">
		{#if engagement?.letter_document_id}
			<Dialog.Header>
				<Dialog.Title>{m.staff_letter_open()} · {engagement.person_name}</Dialog.Title>
				<Dialog.Description>
					{engagement.letter_acknowledged_at
						? m.staff_letter_read_on({ date: date(engagement.letter_acknowledged_at) })
						: m.staff_letter_unread()}
				</Dialog.Description>
			</Dialog.Header>
			<LetterPreview
				path={`/issued-documents/${engagement.letter_document_id}/preview`}
				title={m.staff_letter_open()}
			/>
			<Dialog.Footer>
				<Button variant="ghost" onclick={() => (open = false)}>{m.close()}</Button>
				<Button href={`/api/issued-documents/${engagement.letter_document_id}/pdf`} download>
					<FileDownIcon data-icon="inline-start" />
					{m.st_pdf()}
				</Button>
			</Dialog.Footer>
		{/if}
	</Dialog.Content>
</Dialog.Root>
