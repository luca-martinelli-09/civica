<script lang="ts">
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Dialog from '#lib/components/ui/dialog/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** Domanda prima di perdere modifiche non salvate: restare o uscire lo stesso. */
	let { open = $bindable(false), onleave }: { open?: boolean; onleave: () => void } = $props();
</script>

<Dialog.Root bind:open>
	<Dialog.Content class="sm:max-w-md">
		<Dialog.Header>
			<Dialog.Title>{m.unsaved_title()}</Dialog.Title>
			<Dialog.Description>{m.unsaved_hint()}</Dialog.Description>
		</Dialog.Header>
		<Dialog.Footer>
			<Button variant="ghost" onclick={() => (open = false)}>{m.unsaved_stay()}</Button>
			<Button
				variant="destructive"
				onclick={() => {
					open = false;
					onleave();
				}}>{m.unsaved_leave()}</Button
			>
		</Dialog.Footer>
	</Dialog.Content>
</Dialog.Root>
