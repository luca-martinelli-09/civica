<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { invalidateAll } from '$app/navigation';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** I recapiti di una persona o di un'organizzazione (email, telefono, PEC, sito, social…). */
	let {
		owner,
		points
	}: {
		owner: { person_id: string } | { organization_id: string };
		points: Schemas['ContactPoint'][];
	} = $props();

	const kinds: Record<string, () => string> = {
		email: m.contacts_kind_email,
		phone: m.contacts_kind_phone,
		pec: m.contacts_kind_pec,
		website: m.contacts_kind_website,
		social: m.contacts_kind_social,
		other: m.contacts_kind_other
	};
	const href = (p: Schemas['ContactPoint']) =>
		p.kind === 'email' || p.kind === 'pec'
			? `mailto:${p.value}`
			: p.kind === 'phone'
				? `tel:${p.value}`
				: p.kind === 'website' && /^https?:\/\//.test(p.value)
					? p.value
					: null;

	let open = $state(false);
	let editing = $state<string | null>(null);
	let form = $state({ kind: 'phone', value: '', label: '' });
	let error = $state<string | null>(null);

	function edit(p?: Schemas['ContactPoint']) {
		editing = p?.id ?? null;
		form = { kind: p?.kind ?? 'phone', value: p?.value ?? '', label: p?.label ?? '' };
		open = true;
	}

	const save = () => {
		const body = {
			...owner,
			kind: form.kind,
			value: form.value,
			label: form.label || null
		} satisfies Schemas['ContactPointInput'];
		return editing
			? api(`/contact-points/${editing}`, { method: 'PUT', body })
			: api('/contact-points', { method: 'POST', body });
	};

	async function remove(id: string) {
		error = null;
		try {
			await api(`/contact-points/${id}`, { method: 'DELETE' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	let ask = $state<Confirmation | null>(null);
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.contacts_points_title()}</h2></Card.Title>
		{#if points.length === 0}<Card.Description>{m.contacts_points_empty()}</Card.Description>{/if}
	</Card.Header>
	{#if points.length > 0 || error}
		<Card.Content class="flex flex-col gap-3">
			{#if error}<ErrorAlert message={error} />{/if}
			<ul class="flex flex-col divide-y rounded-md border">
				{#each points as p (p.id)}
					<li class="flex items-center gap-3 px-3 py-2">
						<Badge variant="secondary">{kinds[p.kind]?.() ?? p.kind}</Badge>
						<div class="flex min-w-0 flex-1 flex-col">
							{#if href(p)}
								<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- mailto, tel o sito esterno -->
								<a class="break-all underline-offset-4 hover:underline" href={href(p)}>{p.value}</a>
							{:else}
								<span class="break-all">{p.value}</span>
							{/if}
							{#if p.label}<span class="text-xs text-muted-foreground">{p.label}</span>{/if}
						</div>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.contacts_point_edit({ value: p.value })}
							onclick={() => edit(p)}
						>
							<PencilIcon />
						</Button>
						<Button
							variant="ghost"
							size="icon"
							aria-label={m.contacts_point_remove({ value: p.value })}
							onclick={() =>
								(ask = {
									title: m.contacts_point_remove({ value: p.value }),
									run: () => remove(p.id)
								})}
						>
							<Trash2Icon />
						</Button>
					</li>
				{/each}
			</ul>
		</Card.Content>
	{/if}
	<Card.Footer>
		<Button variant="outline" onclick={() => edit()}>
			<PlusIcon data-icon="inline-start" />
			{m.contacts_point_add()}
		</Button>
	</Card.Footer>
</Card.Root>

<FormDialog
	bind:open
	title={editing ? m.contacts_point_edit_title() : m.contacts_point_add()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="cp-kind">{m.contacts_point_kind()}</Field.FieldLabel>
			<Choice
				id="cp-kind"
				items={Object.entries(kinds).map(([value, label]) => ({ value, label: label() }))}
				bind:value={form.kind}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="cp-value">{m.contacts_point_value()}</Field.FieldLabel>
			<Input id="cp-value" required bind:value={form.value} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="cp-label">{m.contacts_point_label()}</Field.FieldLabel>
			<Input id="cp-label" placeholder={m.contacts_point_label_hint()} bind:value={form.label} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<ConfirmDialog bind:confirmation={ask} />
