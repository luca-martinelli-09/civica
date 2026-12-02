<script lang="ts">
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';

	let { types }: { types: Schemas['RelationshipType'][] } = $props();

	let open = $state(false);
	let editing = $state<string | null>(null);
	let codeTouched = $state(false);
	// i campi numerici legati a <input type="number"> diventano numeri, vuoti restano ''
	let form = $state<{
		code: string;
		name: string;
		min_age: number | string;
		guardian_consent_under: number | string;
		active: boolean;
	}>({
		code: '',
		name: '',
		min_age: '',
		guardian_consent_under: '',
		active: true
	});

	function edit(t?: Schemas['RelationshipType']) {
		editing = t?.id ?? null;
		codeTouched = !!t;
		form = t
			? {
					...t,
					min_age: t.min_age ?? '',
					guardian_consent_under: t.guardian_consent_under ?? ''
				}
			: {
					code: '',
					name: '',
					min_age: '',
					guardian_consent_under: '',
					active: true
				};
		open = true;
	}

	function save() {
		const num = (v: number | string) => (v === '' || v == null ? null : Number(v));
		const body: Schemas['RelationshipTypeInput'] = {
			...form,
			min_age: num(form.min_age),
			guardian_consent_under: num(form.guardian_consent_under)
		};
		return editing
			? api(`/relationship-types/${editing}`, { method: 'PUT', body })
			: api('/relationship-types', { method: 'POST', body });
	}
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.reltype_title()}</h2></Card.Title>
		<Card.Description>{m.reltype_description()}</Card.Description>
	</Card.Header>
	<Card.Content>
		{#if types.length === 0}
			<p class="text-sm text-muted-foreground">{m.reltype_empty()}</p>
		{:else}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each types as t (t.id)}
					<li class="flex items-center gap-3 px-3 py-2" class:opacity-60={!t.active}>
						<div class="flex min-w-0 flex-1 flex-col gap-1">
							<span class="font-medium">{t.name}</span>
							<div class="flex flex-wrap gap-1">
								{#if t.min_age != null}<Badge variant="outline"
										>{m.reltype_min_age_badge({ age: t.min_age })}</Badge
									>{/if}
								{#if t.guardian_consent_under != null}<Badge variant="outline"
										>{m.reltype_consent_badge({ age: t.guardian_consent_under })}</Badge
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
			{m.reltype_new()}
		</Button>
	</Card.Footer>
</Card.Root>

<FormDialog bind:open title={editing ? form.name : m.reltype_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="rt-name">{m.org_name()}</Field.FieldLabel>
			<Input
				id="rt-name"
				required
				bind:value={form.name}
				oninput={() => !codeTouched && (form.code = slug(form.name))}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="rt-code">{m.org_code()}</Field.FieldLabel>
			<Input
				id="rt-code"
				class="font-mono"
				required
				bind:value={form.code}
				oninput={() => (codeTouched = true)}
			/>
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="rt-min">{m.reltype_min_age()}</Field.FieldLabel>
				<Input id="rt-min" type="number" min="0" max="120" bind:value={form.min_age} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="rt-consent">{m.reltype_consent_under()}</Field.FieldLabel>
				<Input
					id="rt-consent"
					type="number"
					min="0"
					max="18"
					bind:value={form.guardian_consent_under}
				/>
			</Field.Field>
		</div>
		<Field.FieldDescription>{m.reltype_requirements_hint()}</Field.FieldDescription>
		<Field.Field orientation="horizontal">
			<Field.FieldLabel for="rt-active">{m.org_active()}</Field.FieldLabel>
			<Switch id="rt-active" bind:checked={form.active} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
