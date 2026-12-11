<script lang="ts">
	import CardList from '#lib/components/app/card-list.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { slug } from '#lib/slug.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { inheritedPaper, kindLabel, paperLabel } from './labels.js';
	import type { PageProps } from './$types';

	/**
	 * Template e modelli. Un template è la pagina intera (la carta intestata) con `{{ content }}`;
	 * un modello è il documento, che può stare dentro un template. Il formato si eredita.
	 */
	let { data }: PageProps = $props();

	const isLayout = (kind: string) => kind === 'layout' || kind === 'email_layout';
	const layouts = $derived(data.templates.filter((t) => isLayout(t.kind)));
	const models = $derived(data.templates.filter((t) => !isLayout(t.kind) && t.kind !== 'email'));
	const nameOf = (code: string | null | undefined) =>
		data.templates.find((t) => t.code === code)?.name ?? code ?? '';
	const paperOf = (t: Schemas['TemplateSummary']) => {
		if (t.kind.startsWith('email')) return '—';
		const own = t.paper ?? inheritedPaper(data.templates, t.parent_code);
		const label = own ? (paperLabel[own]?.() ?? own) : '';
		return t.paper ? label : m.tpl_paper_inherited({ paper: label });
	};
	const open = (code: string) => goto(resolve('/(app)/impostazioni/modelli/[code]', { code }));

	// un modello nasce come copia di una lettera o di un attestato, e si cambia da lì
	const bases = $derived(models.filter((t) => t.issuable));
	let creating = $state(false);
	let form = $state({ name: '', base: '' });
	function start() {
		form = { name: '', base: bases[0]?.code ?? '' };
		creating = true;
	}
	async function create() {
		const base = await api<Schemas['TemplateDetail']>(
			`/document-templates/${encodeURIComponent(form.base)}`
		);
		const code = slug(form.name);
		await api('/document-templates', {
			method: 'POST',
			body: {
				code,
				kind: base.template.kind,
				name: form.name,
				paper: base.template.paper,
				parent_code: base.template.parent_code,
				html: base.template.html,
				guardian_signature_rule: base.template.guardian_signature_rule,
				fields: base.template.fields
			} satisfies Schemas['NewTemplate']
		});
		await open(code);
	}

	// il modello di una notifica parte dal testo di sistema
	async function customize(code: string) {
		await api(`/email-notices/${encodeURIComponent(code)}/customize`, { method: 'POST' });
		await open(code);
	}

	// un template nuovo estende di solito la carta intestata e aggiunge qualcosa attorno
	let creatingLayout = $state(false);
	let layoutForm = $state({ name: '', family: 'layout', parent: '', paper: 'a4' });
	const parents = $derived(layouts.filter((t) => t.kind === layoutForm.family));
	function startLayout() {
		layoutForm = { name: '', family: 'layout', parent: 'carta-intestata', paper: 'a4' };
		creatingLayout = true;
	}
	// le email partono dal template email di base, i documenti dalla carta intestata
	$effect(() => {
		if (!parents.some((t) => t.code === layoutForm.parent))
			layoutForm.parent = parents[0]?.code ?? '';
	});
	async function createLayout() {
		const code = slug(layoutForm.name);
		const parent = layoutForm.parent || null;
		await api('/document-templates', {
			method: 'POST',
			body: {
				code,
				kind: layoutForm.family,
				name: layoutForm.name,
				paper: parent || layoutForm.family === 'email_layout' ? null : layoutForm.paper,
				parent_code: parent,
				html: parent
					? '<div>\n  {{ content }}\n</div>\n<footer style="margin-top: 24pt; font-size: 8pt;">{{ org.name }}</footer>\n'
					: '<style>\n  body { font-family: "DejaVu Sans", sans-serif; font-size: 10pt; }\n</style>\n{{ content }}\n'
			} satisfies Schemas['NewTemplate']
		});
		await open(code);
	}
</script>

<svelte:head><title>{m.tpl_title()} · {m.app_name()}</title></svelte:head>

{#snippet list(rows: Schemas['TemplateSummary'][], withKind: boolean)}
	<div class="hidden md:block">
		<Table.Root>
			<Table.Header>
				<Table.Row>
					<Table.Head>{m.tpl_name()}</Table.Head>
					{#if withKind}<Table.Head>{m.docs_type()}</Table.Head>{/if}
					<Table.Head>{m.tpl_parent()}</Table.Head>
					<Table.Head>{m.tpl_paper()}</Table.Head>
					<Table.Head>{m.tpl_versions()}</Table.Head>
					<Table.Head><span class="sr-only">{m.tpl_edit()}</span></Table.Head>
				</Table.Row>
			</Table.Header>
			<Table.Body>
				{#each rows as t (t.code)}
					<Table.Row>
						<Table.Cell class="max-w-md whitespace-normal">
							<span class="font-medium">{t.name}</span>
							{#if t.description}
								<p class="text-xs text-muted-foreground">{t.description}</p>
							{/if}
						</Table.Cell>
						{#if withKind}<Table.Cell>{kindLabel[t.kind]?.() ?? t.kind}</Table.Cell>{/if}
						<Table.Cell class="text-muted-foreground">
							{t.parent_code ? nameOf(t.parent_code) : m.tpl_parent_none()}
						</Table.Cell>
						<Table.Cell>{paperOf(t)}</Table.Cell>
						<Table.Cell>
							<Badge variant="secondary">{m.tpl_version({ version: t.version })}</Badge>
						</Table.Cell>
						<Table.Cell class="text-right">
							<Button
								variant="outline"
								size="sm"
								href={resolve('/(app)/impostazioni/modelli/[code]', { code: t.code })}
							>
								{m.tpl_edit()}
							</Button>
						</Table.Cell>
					</Table.Row>
				{/each}
			</Table.Body>
		</Table.Root>
	</div>
	<CardList items={rows} key={(t) => t.code}>
		{#snippet item(t)}
			<div class="flex min-w-0 flex-1 flex-col gap-1">
				<span class="flex items-start gap-2">
					<span class="min-w-0 flex-1 font-medium">{t.name}</span>
					<Badge variant="secondary">{m.tpl_version({ version: t.version })}</Badge>
				</span>
				{#if t.description}<span class="text-xs text-muted-foreground">{t.description}</span>{/if}
				<span class="text-muted-foreground">
					{[
						withKind ? (kindLabel[t.kind]?.() ?? t.kind) : null,
						paperOf(t),
						t.parent_code ? nameOf(t.parent_code) : null
					]
						.filter(Boolean)
						.join(' · ')}
				</span>
			</div>
			<Button
				variant="outline"
				size="sm"
				href={resolve('/(app)/impostazioni/modelli/[code]', { code: t.code })}
			>
				{m.tpl_edit()}
			</Button>
		{/snippet}
	</CardList>
{/snippet}

<div class="flex flex-col gap-6">
	<PageHeader title={m.tpl_title()} description={m.tpl_description()} />

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.tpl_layouts_title()}</h2></Card.Title>
			<Card.Description>{m.tpl_layouts_description({ token: '{{ content }}' })}</Card.Description>
			<Card.Action>
				<Button variant="outline" onclick={startLayout}>
					<PlusIcon data-icon="inline-start" />
					{m.tpl_new_layout()}
				</Button>
			</Card.Action>
		</Card.Header>
		<Card.Content>{@render list(layouts, true)}</Card.Content>
	</Card.Root>

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.tpl_models_title()}</h2></Card.Title>
			<Card.Description>{m.tpl_models_description()}</Card.Description>
			<Card.Action>
				<Button onclick={start}>
					<PlusIcon data-icon="inline-start" />
					{m.tpl_new()}
				</Button>
			</Card.Action>
		</Card.Header>
		<Card.Content>{@render list(models, true)}</Card.Content>
	</Card.Root>

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.tpl_emails_title()}</h2></Card.Title>
			<Card.Description>{m.tpl_emails_description()}</Card.Description>
		</Card.Header>
		<Card.Content>
			<ul class="flex flex-col divide-y rounded-md border">
				{#each data.notices as n (n.code)}
					<li class="flex flex-wrap items-center gap-3 px-3 py-2">
						<div class="flex min-w-0 flex-1 flex-col">
							<span class="font-medium">{n.name}</span>
							<span class="text-xs text-muted-foreground">{n.description}</span>
						</div>
						{#if n.version}
							<Badge variant="secondary">{m.tpl_version({ version: n.version })}</Badge>
							<Button
								variant="outline"
								size="sm"
								href={resolve('/(app)/impostazioni/modelli/[code]', { code: n.code })}
							>
								{m.tpl_edit()}
							</Button>
						{:else}
							<span class="text-xs text-muted-foreground">{m.tpl_email_system()}</span>
							<Button variant="outline" size="sm" onclick={() => customize(n.code)}>
								{m.tpl_email_customize()}
							</Button>
						{/if}
					</li>
				{/each}
			</ul>
		</Card.Content>
	</Card.Root>
</div>

<FormDialog
	bind:open={creating}
	title={m.tpl_new()}
	description={m.tpl_new_hint()}
	onsubmit={create}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="new-name">{m.tpl_name()}</Field.FieldLabel>
			<Input id="new-name" required maxlength={120} bind:value={form.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="new-base">{m.tpl_new_base()}</Field.FieldLabel>
			<Choice
				id="new-base"
				items={bases.map((t) => ({ value: t.code, label: t.name }))}
				bind:value={form.base}
			/>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={creatingLayout}
	title={m.tpl_new_layout()}
	description={m.tpl_new_layout_hint({ token: '{{ content }}' })}
	onsubmit={createLayout}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="layout-name">{m.tpl_name()}</Field.FieldLabel>
			<Input id="layout-name" required maxlength={120} bind:value={layoutForm.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="layout-family">{m.tpl_layout_for()}</Field.FieldLabel>
			<Choice
				id="layout-family"
				items={[
					{ value: 'layout', label: m.tpl_kind_layout() },
					{ value: 'email_layout', label: m.tpl_kind_email_layout() }
				]}
				bind:value={layoutForm.family}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="layout-parent">{m.tpl_parent()}</Field.FieldLabel>
			<Choice
				id="layout-parent"
				items={[
					{ value: '', label: m.tpl_parent_none() },
					...parents.map((t) => ({ value: t.code, label: t.name }))
				]}
				bind:value={layoutForm.parent}
			/>
		</Field.Field>
		{#if !layoutForm.parent && layoutForm.family === 'layout'}
			<Field.Field>
				<Field.FieldLabel for="layout-paper">{m.tpl_paper()}</Field.FieldLabel>
				<Choice
					id="layout-paper"
					items={Object.entries(paperLabel).map(([value, label]) => ({ value, label: label() }))}
					bind:value={layoutForm.paper}
				/>
			</Field.Field>
		{/if}
	</Field.FieldGroup>
</FormDialog>
