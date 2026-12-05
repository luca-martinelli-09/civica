<script lang="ts">
	import XIcon from '@lucide/svelte/icons/x';
	import ContactPicker, { type Contact } from '#lib/components/contacts/contact-picker.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Un testo in cui `@` più almeno due lettere apre la scelta di una persona o organizzazione:
	 * il nome entra nel testo e il contatto fra le etichette sotto il campo.
	 */
	let {
		id,
		value = $bindable(''),
		contacts = $bindable([]),
		required = false
	}: {
		id: string;
		value: string;
		contacts: Contact[];
		required?: boolean;
	} = $props();

	// shortcut: guarda solo la fine del testo, non la posizione del cursore
	const fragment = $derived(/(?:^|\s)@([^\s@]{2,})$/.exec(value)?.[1] ?? null);

	function pick(contact: Contact) {
		value = value.replace(/@[^\s@]{2,}$/, `@${contact.name} `);
		if (!contacts.some((c) => c.kind === contact.kind && c.id === contact.id))
			contacts = [...contacts, contact];
	}
</script>

<Input {id} {required} bind:value />
{#if fragment}
	<div class="flex flex-col gap-1">
		<span class="text-xs text-muted-foreground">{m.tasks_mention_hint({ text: fragment })}</span>
		<ContactPicker id="{id}-mention" onpick={pick} />
	</div>
{/if}
{#if contacts.length > 0}
	<div class="flex flex-wrap gap-1">
		{#each contacts as c (`${c.kind}:${c.id}`)}
			<Badge variant="secondary" class="gap-1">
				{c.name}
				<Button
					variant="ghost"
					size="icon"
					class="size-4"
					aria-label={m.contacts_log_party_remove({ name: c.name })}
					onclick={() => (contacts = contacts.filter((x) => x !== c))}
				>
					<XIcon class="size-3" />
				</Button>
			</Badge>
		{/each}
	</div>
{/if}
