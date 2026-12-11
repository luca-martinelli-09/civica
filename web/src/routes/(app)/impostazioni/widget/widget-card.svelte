<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { embedCode } from '#lib/widget.js';

	/** Siti che possono mostrare i widget dell'ente, e il codice da incollare. */
	let { origins }: { origins: string[] } = $props();

	// svelte-ignore state_referenced_locally
	let text = $state(origins.join('\n'));
	let error = $state<string | null>(null);
	let saved = $state(false);
	const widgets = $derived([{ value: '/widget/attivita', label: m.public_offers_title() }]);
	let widget = $state('/widget/attivita');
	const snippet = $derived(embedCode(widget, widgets.find((w) => w.value === widget)?.label ?? ''));

	async function save() {
		error = null;
		saved = false;
		try {
			await api('/widget-origins', {
				method: 'PUT',
				body: { origins: text.split('\n') } satisfies Schemas['WidgetOrigins']
			});
			saved = true;
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? m.widgets_invalid() : m.error_internal();
		}
	}
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.widgets_title()}</h2></Card.Title>
		<Card.Description>{m.widgets_description()}</Card.Description>
	</Card.Header>
	<Card.Content class="flex flex-col gap-4">
		<Field.Field>
			<Field.FieldLabel for="widget-origins">{m.widgets_origins()}</Field.FieldLabel>
			<Textarea
				id="widget-origins"
				rows={3}
				class="font-mono text-xs"
				placeholder="https://www.esempio.it"
				bind:value={text}
			/>
			<Field.FieldDescription>{m.widgets_origins_hint()}</Field.FieldDescription>
		</Field.Field>
		{#if error}<ErrorAlert message={error} />{/if}
		<Field.Field>
			<Field.FieldLabel for="widget-snippet">{m.widgets_snippet()}</Field.FieldLabel>
			<Choice class="w-fit" aria-label={m.widgets_which()} items={widgets} bind:value={widget} />
			<Textarea id="widget-snippet" rows={3} readonly class="font-mono text-xs" value={snippet} />
		</Field.Field>
	</Card.Content>
	<Card.Footer class="gap-2">
		<Button variant="outline" onclick={save}>{m.widgets_save()}</Button>
		{#if saved}<span class="text-sm text-muted-foreground">{m.widgets_saved()}</span>{/if}
	</Card.Footer>
</Card.Root>
