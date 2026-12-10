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
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/** I recapiti di una persona o di un'organizzazione (email, telefono, PEC, sito, social…). */
	let {
		owner,
		points,
		primary = {}
	}: {
		owner: { person_id: string } | { organization_id: string };
		points: Schemas['ContactPoint'][];
		/** Email e telefono della scheda: in cima, si cambiano da «Modifica». */
		primary?: { email?: string | null; phone?: string | null; emailSuppressed?: boolean };
	} = $props();
	const main = $derived(
		[
			primary.email && { kind: 'email', value: primary.email },
			primary.phone && { kind: 'phone', value: primary.phone }
		].filter((x): x is { kind: string; value: string } => !!x)
	);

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

{#snippet value(p: { kind: string; value: string })}
	{@const link = href(p as Schemas['ContactPoint'])}
	{#if link}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- mailto, tel o sito esterno -->
		<a class="break-all underline-offset-4 hover:underline" href={link}>{p.value}</a>
	{:else}
		<span class="break-all">{p.value}</span>
	{/if}
{/snippet}

<!-- una sezione della panoramica, come Identità e Indirizzo -->
<section class="flex flex-col gap-2">
	<div class="flex items-center justify-between gap-2">
		<h2 class="text-sm font-semibold">{m.contacts_points_title()}</h2>
		<Button variant="ghost" size="sm" class="-my-1.5" onclick={() => edit()}>
			<PlusIcon data-icon="inline-start" />
			{m.contacts_point_add()}
		</Button>
	</div>
	{#if error}<ErrorAlert message={error} />{/if}
	{#if main.length === 0 && points.length === 0}
		<p class="text-sm text-muted-foreground">{m.contacts_points_empty()}</p>
	{:else}
		<ul class="flex flex-col gap-0.5 text-sm">
			{#each main as p (p.kind)}
				<li class="flex min-h-7 items-center gap-3">
					<span class="w-20 shrink-0 text-muted-foreground">{kinds[p.kind]?.() ?? p.kind}</span>
					<div class="flex min-w-0 flex-1 flex-wrap items-center gap-x-2">
						{@render value(p)}
						<span class="text-xs text-muted-foreground" title={m.contacts_primary_hint()}
							>{m.contacts_primary()}</span
						>
						{#if p.kind === 'email' && primary.emailSuppressed}
							<Badge variant="destructive" title={m.person_email_suppressed_hint()}>
								{m.person_email_suppressed()}
							</Badge>
						{/if}
					</div>
				</li>
			{/each}
			{#each points as p (p.id)}
				<li class="flex min-h-7 items-center gap-3">
					<span class="w-20 shrink-0 text-muted-foreground">{kinds[p.kind]?.() ?? p.kind}</span>
					<div class="flex min-w-0 flex-1 flex-col">
						{@render value(p)}
						{#if p.label}<span class="text-xs text-muted-foreground">{p.label}</span>{/if}
					</div>
					<Button
						variant="ghost"
						size="icon-sm"
						aria-label={m.contacts_point_edit({ value: p.value })}
						onclick={() => edit(p)}
					>
						<PencilIcon />
					</Button>
					<Button
						variant="ghost"
						size="icon-sm"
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
	{/if}
</section>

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
