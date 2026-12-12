<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { slug } from '#lib/slug.js';
	import type { PageProps } from './$types';

	/**
	 * Nuovo widget o modifica: cosa mostra (le attività, o gli spazi ed eventi aperti a tutti: tutti,
	 * uno, o quelli con un tag) e lo stile, con l'anteprima dal vivo accanto.
	 */
	let { data }: PageProps = $props();

	type Form = Omit<Schemas['WidgetInput'], 'style'> & { style: Schemas['WidgetStyle'] };
	const blank = (): Form => ({
		code: '',
		name: '',
		kind: 'spaces',
		target: null,
		style: {
			primary: '#161616',
			background: '#ffffff',
			radius: 'medium',
			font: 'sans',
			title: true
		}
	});
	// lo stato del modulo nasce dal widget caricato e poi vive per conto suo
	const widget = untrack(() => data.widget);
	let form = $state<Form>(
		widget
			? {
					code: widget.code,
					name: widget.name,
					kind: widget.kind,
					target: widget.target,
					style: { ...widget.style }
				}
			: blank()
	);
	let target = $state(widget?.target ?? '');
	const kinds = $derived([
		{ value: 'activities', label: m.widget_kind_activities() },
		{ value: 'spaces', label: m.widget_kind_spaces() }
	]);
	const targets = $derived([
		{ value: '', label: m.widget_target_all() },
		...(form.kind === 'spaces'
			? [
					...data.spaces.map((s) => ({ value: s.code, label: s.name })),
					...[...new Set(data.spaces.flatMap((s) => s.tags))].map((t) => ({
						value: `#${t}`,
						label: m.widget_target_tag({ tag: t })
					}))
				]
			: [])
	]);
	// cambiando tipo l'evento o lo spazio scelto non vale più
	let kind = '';
	$effect(() => {
		if (kind && kind !== form.kind) target = '';
		kind = form.kind;
	});
	const body = $derived({ ...form, target: target || null });
	const preview = $derived(`/widget/w/anteprima?w=${encodeURIComponent(JSON.stringify(body))}`);

	async function save() {
		if (widget) return api(`/widgets/${widget.id}`, { method: 'PUT', body });
		const { id } = await api<Schemas['Widget']>('/widgets', { method: 'POST', body });
		// il widget nuovo apre la sua pagina, al posto del modulo vuoto
		await goto(resolve('/(app)/impostazioni/widget/[id]', { id }), {
			replaceState: true,
			invalidateAll: true
		});
	}
	const back = resolve('/(app)/impostazioni/widget');
	const crumbs = [
		{ label: m.nav_settings(), href: resolve('/(app)/impostazioni/organizzazione') },
		{ label: m.widget_title(), href: back }
	];
	const title = widget ? m.widget_edit({ name: widget.name }) : m.widget_new();
</script>

<svelte:head><title>{title} · {m.app_name()}</title></svelte:head>

<FormPage
	{title}
	{crumbs}
	cancelHref={widget ? undefined : back}
	value={[form, target]}
	onsubmit={save}
>
	<FormSection title={m.booking_section_general()}>
		<Field.Field>
			<Field.FieldLabel for="wg-name">{m.org_name()}</Field.FieldLabel>
			<Input
				id="wg-name"
				required
				bind:value={form.name}
				oninput={() => {
					if (!widget) form.code = slug(form.name);
				}}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="wg-code">{m.widget_code()}</Field.FieldLabel>
			<Input
				id="wg-code"
				required
				pattern="[a-z0-9][a-z0-9_\-]*"
				disabled={!!widget}
				class="font-mono"
				bind:value={form.code}
			/>
			<Field.FieldDescription>{m.widget_code_hint()}</Field.FieldDescription>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="wg-kind">{m.widget_kind()}</Field.FieldLabel>
			<Choice id="wg-kind" items={kinds} bind:value={form.kind} />
		</Field.Field>
		{#if form.kind !== 'activities'}
			<Field.Field>
				<Field.FieldLabel for="wg-target">{m.widget_target()}</Field.FieldLabel>
				<Choice id="wg-target" items={targets} bind:value={target} />
			</Field.Field>
		{/if}
	</FormSection>

	<FormSection title={m.widget_section_style()} columns={1}>
		<!-- lo stile sopra l'anteprima dal vivo -->
		<div class="grid items-start gap-6 md:grid-cols-[18rem_1fr]">
			<Field.FieldGroup>
				<div class="grid grid-cols-2 gap-4">
					<Field.Field>
						<Field.FieldLabel for="wg-primary">{m.widget_primary()}</Field.FieldLabel>
						<Input id="wg-primary" type="color" class="h-11 p-1" bind:value={form.style.primary} />
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="wg-background">{m.widget_background()}</Field.FieldLabel>
						<Input
							id="wg-background"
							type="color"
							class="h-11 p-1"
							bind:value={form.style.background}
						/>
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="wg-radius">{m.widget_radius()}</Field.FieldLabel>
						<Choice
							id="wg-radius"
							items={[
								{ value: 'none', label: m.widget_radius_none() },
								{ value: 'small', label: m.widget_radius_small() },
								{ value: 'medium', label: m.widget_radius_medium() },
								{ value: 'large', label: m.widget_radius_large() }
							]}
							bind:value={form.style.radius}
						/>
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="wg-font">{m.widget_font()}</Field.FieldLabel>
						<Choice
							id="wg-font"
							items={[
								{ value: 'sans', label: m.widget_font_sans() },
								{ value: 'serif', label: m.widget_font_serif() },
								{ value: 'system', label: m.widget_font_system() }
							]}
							bind:value={form.style.font}
						/>
					</Field.Field>
				</div>
				<SwitchField id="wg-title" label={m.widget_show_title()} bind:checked={form.style.title} />
			</Field.FieldGroup>
			<Field.Field>
				<Field.FieldLabel>{m.widget_preview()}</Field.FieldLabel>
				<iframe
					title={m.widget_preview()}
					src={preview}
					class="h-96 w-full rounded-md border bg-background"
				></iframe>
			</Field.Field>
		</div>
	</FormSection>
</FormPage>
