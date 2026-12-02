<script lang="ts">
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	let { types }: { types: Schemas['DocumentType'][] } = $props();

	let open = $state(false);
	let editing = $state<string | null>(null);
	let codeTouched = $state(false);
	/** I giorni di avviso si scrivono separati da virgola: "30, 15, 0". */
	let days = $state('30, 15, 0');
	let form = $state<Schemas['DocumentTypeInput']>(blank());

	function blank(): Schemas['DocumentTypeInput'] {
		return {
			code: '',
			name: '',
			has_expiry: true,
			privacy_class: 'common',
			needs_verification: false,
			reminder_days: [30, 15, 0],
			active: true
		};
	}

	function edit(t?: Schemas['DocumentType']) {
		editing = t?.id ?? null;
		codeTouched = !!t;
		form = t ? { ...t } : blank();
		days = form.reminder_days.join(', ');
		open = true;
	}

	function save() {
		const body = {
			...form,
			reminder_days: days
				.split(',')
				.map((d) => d.trim())
				.filter(Boolean)
				.map(Number)
		};
		return editing
			? api(`/document-types/${editing}`, { method: 'PUT', body })
			: api('/document-types', { method: 'POST', body });
	}
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.doctypes_title()}</h2></Card.Title>
		<Card.Description>{m.doctypes_description()}</Card.Description>
	</Card.Header>
	<Card.Content>
		{#if types.length === 0}
			<p class="text-sm text-muted-foreground">{m.doctypes_empty()}</p>
		{:else}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each types as t (t.id)}
					<li class="flex items-center gap-3 px-3 py-2" class:opacity-60={!t.active}>
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{t.name}</span>
							<div class="flex flex-wrap gap-1">
								{#if t.has_expiry}
									<Badge variant="outline">
										{m.doctypes_reminders({ days: t.reminder_days.join(', ') })}
									</Badge>
								{/if}
								{#if t.privacy_class === 'special'}<Badge variant="outline"
										>{m.privacy_special()}</Badge
									>{/if}
							</div>
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.org_edit({ name: t.name })}
							onclick={() => edit(t)}
						>
							<PencilIcon />
						</Button>
					</li>
				{/each}
			</ul>
		{/if}
	</Card.Content>
	<Card.Footer>
		<Button variant="outline" onclick={() => edit()}>
			<PlusIcon data-icon="inline-start" />
			{m.doctypes_new()}
		</Button>
	</Card.Footer>
</Card.Root>

<FormDialog bind:open title={editing ? form.name : m.doctypes_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="dt-name">{m.org_name()}</Field.FieldLabel>
			<Input
				id="dt-name"
				required
				bind:value={form.name}
				oninput={() => !codeTouched && (form.code = slug(form.name))}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="dt-code">{m.org_code()}</Field.FieldLabel>
			<Input
				id="dt-code"
				class="font-mono"
				required
				bind:value={form.code}
				oninput={() => (codeTouched = true)}
			/>
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Checkbox id="dt-expiry" bind:checked={form.has_expiry} />
			<Field.FieldLabel for="dt-expiry" class="font-normal"
				>{m.doctypes_has_expiry()}</Field.FieldLabel
			>
		</Field.Field>
		{#if form.has_expiry}
			<Field.Field>
				<Field.FieldLabel for="dt-days">{m.doctypes_days()}</Field.FieldLabel>
				<Input id="dt-days" inputmode="numeric" bind:value={days} />
				<Field.FieldDescription>{m.doctypes_days_hint()}</Field.FieldDescription>
			</Field.Field>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="dt-privacy">{m.field_privacy()}</Field.FieldLabel>
			<Choice
				id="dt-privacy"
				items={[
					{ value: 'common', label: m.privacy_common() },
					{ value: 'special', label: m.privacy_special() }
				]}
				bind:value={form.privacy_class}
			/>
		</Field.Field>
		<Field.Field orientation="horizontal">
			<Checkbox id="dt-verify" bind:checked={form.needs_verification} />
			<Field.FieldLabel for="dt-verify" class="font-normal"
				>{m.doctypes_verification()}</Field.FieldLabel
			>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
