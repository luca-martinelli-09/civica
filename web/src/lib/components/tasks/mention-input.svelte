<script lang="ts">
	import XIcon from '@lucide/svelte/icons/x';
	import type { ComboItem } from '#lib/components/app/combobox.svelte';
	import {
		contactOf,
		searchContacts,
		type Contact
	} from '#lib/components/contacts/contact-picker.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Un testo in cui `@` più almeno due lettere cerca persone e organizzazioni con quelle lettere:
	 * la scelta mette il nome nel testo e il contatto fra le etichette sotto il campo.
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

	let found = $state<ComboItem[]>([]);

	$effect(() => {
		const q = fragment;
		found = [];
		if (!q) return;
		const ctl = new AbortController();
		const timer = setTimeout(
			() =>
				searchContacts(q, ctl.signal)
					.then((items) => (found = items.slice(0, 8)))
					.catch(() => {}), // una ricerca fallita o annullata lascia solo il testo
			250
		);
		return () => {
			clearTimeout(timer);
			ctl.abort();
		};
	});

	function pick(contact: Contact) {
		value = value.replace(/@[^\s@]{2,}$/, `@${contact.name} `);
		if (!contacts.some((c) => c.kind === contact.kind && c.id === contact.id))
			contacts = [...contacts, contact];
	}
</script>

<Input {id} {required} bind:value />
{#if fragment && found.length > 0}
	<div
		class="flex flex-col gap-1 rounded-md border p-1"
		role="group"
		aria-label={m.tasks_mention_hint({ text: fragment })}
	>
		<span class="px-2 text-xs text-muted-foreground"
			>{m.tasks_mention_hint({ text: fragment })}</span
		>
		{#each found as item (item.value)}
			<Button
				variant="ghost"
				size="sm"
				class="h-auto justify-start py-1 text-left"
				onclick={() => pick(contactOf(item))}
			>
				<span>{item.label}</span>
				{#if item.hint}<span class="truncate text-xs text-muted-foreground">{item.hint}</span>{/if}
			</Button>
		{/each}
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
