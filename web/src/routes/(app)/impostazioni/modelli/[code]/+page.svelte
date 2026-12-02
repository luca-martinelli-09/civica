<script lang="ts">
	import DocumentPreview from '#lib/components/templates/document-preview.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import ArrowLeftIcon from '@lucide/svelte/icons/arrow-left';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import { api, apiRaw, ApiError, downloadBlob, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import RichText from '#lib/components/templates/rich-text.svelte';
	import FieldsEditor from '#lib/components/templates/fields-editor.svelte';
	import { applySections, cleanRich, fields, sections } from '#lib/template-texts.js';
	import { inheritedPaper, kindLabel, paperLabel } from '../labels.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const example = '{% if person.city %}{{ person.full_name }}, {{ person.city }}{% endif %}';

	const template = $derived(data.detail.template);
	const latest = $derived(data.detail.versions[0]?.version ?? template.version);
	// a ogni versione caricata il modulo riparte da lì
	let name = $derived(template.name);
	let description = $derived(template.description ?? '');
	const notice = $derived(
		template.kind === 'email' ? data.notices.find((n) => n.code === template.code) : undefined
	);
	// formato vuoto = dal template che estende
	let paper = $derived(template.paper ?? '');
	let parent = $derived(template.parent_code ?? '');
	// si estende un template, mai sé stessi
	// le email hanno i loro template, senza formato
	const email = $derived(template.kind.startsWith('email'));
	const layouts = $derived(
		data.all.filter(
			(t) => t.kind === (email ? 'email_layout' : 'layout') && t.code !== template.code
		)
	);
	let subject = $derived(template.subject ?? '');
	const inherited = $derived(inheritedPaper(data.all, parent || null));
	const effectivePaper = $derived(email ? 'email' : paper || inherited || 'a4');
	let html = $derived(template.html);
	let signatures = $derived(template.guardian_signature_rule ?? '');
	// editor visivo: i testi segnati nel modello, modificati qui e applicati all'anteprima
	const found = $derived(sections(template.html));
	let texts = $state<Record<string, string>>({});
	// campi da scrivere all'emissione: si pubblicano con la versione successiva
	let fieldList = $state<Schemas['TemplateField'][]>([]);
	$effect(() => {
		void template.version;
		texts = {};
		fieldList = template.fields.map((f) => ({ ...f }));
	});
	const fieldsChanged = $derived(JSON.stringify(fieldList) !== JSON.stringify(template.fields));
	const withFields = $derived(['letter', 'certificate'].includes(template.kind));
	const tokens = $derived([
		...(fields[template.kind] ?? []),
		...fieldList.map((f) => `fields.${f.key}`)
	]);
	const shown = $derived(applySections(html, texts));
	const canCode = $derived(data.detail.can_code);
	const sectionLabel = (name: string) =>
		name.charAt(0).toUpperCase() + name.slice(1).replaceAll('-', ' ');
	let preview = $state('');
	let error = $state<{ message: string; detail?: string } | null>(null);
	let saved = $state<number | null>(null);
	let pending = $state(false);
	let timer: ReturnType<typeof setTimeout> | undefined;

	const fail = (e: unknown) =>
		(error =
			e instanceof ApiError
				? { message: e.message, detail: e.detail }
				: { message: m.error_internal() });

	const request = (format: 'html' | 'pdf') => ({
		method: 'POST',
		body: {
			kind: template.kind,
			code: template.code,
			subject: template.kind === 'email' ? subject : null,
			paper: email ? null : paper || null,
			parent_code: parent || null,
			html: shown,
			format,
			fields: fieldList
		} satisfies Schemas['PreviewRequest']
	});

	// anteprima dal vivo, con lo stesso motore dell'emissione
	$effect(() => {
		const init = request('html');
		clearTimeout(timer);
		timer = setTimeout(async () => {
			try {
				const page = await (await apiRaw('/document-templates/preview', init)).text();
				preview = page;
				error = null;
			} catch (e) {
				fail(e);
			}
		}, 350);
		return () => clearTimeout(timer);
	});

	async function pdf() {
		try {
			await downloadBlob(
				await apiRaw('/document-templates/preview', request('pdf')),
				`${template.code}.pdf`
			);
		} catch (e) {
			fail(e);
		}
	}

	async function publish() {
		pending = true;
		saved = null;
		try {
			const v = await api<Schemas['TemplateVersion']>(
				`/document-templates/${encodeURIComponent(template.code)}/versions`,
				{
					method: 'POST',
					body: {
						name,
						description: description.trim() || null,
						subject: template.kind === 'email' ? subject : null,
						paper: email ? null : paper || null,
						parent_code: parent || null,
						html,
						guardian_signature_rule: signatures || null,
						fields: fieldList
					} satisfies Schemas['NewVersion']
				}
			);
			await goto(resolve('/(app)/impostazioni/modelli/[code]', { code: template.code }), {
				refreshAll: true,
				reset: false
			});
			saved = v.version;
		} catch (e) {
			fail(e);
		} finally {
			pending = false;
		}
	}

	async function publishTexts() {
		pending = true;
		saved = null;
		try {
			const v = await api<Schemas['TemplateVersion']>(
				`/document-templates/${encodeURIComponent(template.code)}/texts`,
				{
					method: 'POST',
					body: {
						texts: Object.entries(texts).map(([name, html]) => ({ name, html })),
						fields: fieldsChanged ? fieldList : null
					} satisfies Schemas['TextsInput']
				}
			);
			await goto(resolve('/(app)/impostazioni/modelli/[code]', { code: template.code }), {
				refreshAll: true,
				reset: false
			});
			saved = v.version;
		} catch (e) {
			fail(e);
		} finally {
			pending = false;
		}
	}

	function pick(version: string) {
		const base = resolve('/(app)/impostazioni/modelli/[code]', { code: template.code });
		const query = Number(version) === latest ? '' : `?version=${version}`;
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- base viene da resolve()
		goto(base + query, { reset: false });
	}

	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
</script>

<svelte:head><title>{template.name} · {m.tpl_title()} · {m.app_name()}</title></svelte:head>

<div class="flex flex-col gap-6">
	<header class="flex flex-col gap-2">
		<Button
			variant="ghost"
			size="sm"
			class="self-start"
			href={resolve('/(app)/impostazioni/modelli')}
		>
			<ArrowLeftIcon data-icon="inline-start" />
			{m.tpl_back()}
		</Button>
		<div class="flex flex-wrap items-end justify-between gap-3">
			<div class="flex flex-col gap-1">
				<h1 class="text-2xl font-semibold">{template.name}</h1>
				<p class="text-muted-foreground">
					{kindLabel[template.kind]?.() ?? template.kind}
					{#if !email}· {m.tpl_issued_count({ count: template.issued })}{/if}
				</p>
			</div>
			<Field.Field class="w-auto">
				<Field.FieldLabel for="tpl-version" class="sr-only">{m.tpl_versions()}</Field.FieldLabel>
				<Choice
					id="tpl-version"
					items={data.detail.versions.map((v) => ({
						value: String(v.version),
						label: m.tpl_version_of({ version: v.version, date: date(v.created_at) })
					}))}
					value={String(template.version)}
					onchange={(v) => pick(v)}
				/>
			</Field.Field>
		</div>
	</header>

	{#if saved !== null}
		<Alert.Root>
			<CircleCheckIcon />
			<Alert.Title>{m.tpl_published({ version: saved })}</Alert.Title>
		</Alert.Root>
	{/if}
	{#if template.version !== latest}
		<Alert.Root>
			<Alert.Description>{m.tpl_old_version({ version: latest + 1 })}</Alert.Description>
		</Alert.Root>
	{/if}

	<div class="grid gap-6 xl:grid-cols-2">
		<div class="flex flex-col gap-6">
			{#if found.length}
				<Card.Root>
					<Card.Header>
						<Card.Title><h2>{m.tpl_texts()}</h2></Card.Title>
						<Card.Description>{m.tpl_texts_hint()}</Card.Description>
					</Card.Header>
					<Card.Content class="flex flex-col gap-4">
						{#key template.version}
							{#each found as sec (sec.name)}
								<RichText
									id={`txt-${sec.name}`}
									label={sectionLabel(sec.name)}
									html={sec.html}
									fields={tokens}
									onchange={(value) => (texts = { ...texts, [sec.name]: cleanRich(value) })}
								/>
							{/each}
						{/key}
						{#if error && !canCode}
							<ErrorAlert
								message={error.detail ? `${error.message} ${error.detail}` : error.message}
							/>
						{/if}
					</Card.Content>
					<Card.Footer>
						<Button
							onclick={publishTexts}
							disabled={pending || (Object.keys(texts).length === 0 && !fieldsChanged)}
						>
							{#if pending}<Spinner data-icon="inline-start" />{/if}
							{m.tpl_publish_texts({ version: latest + 1 })}
						</Button>
					</Card.Footer>
				</Card.Root>
			{:else if !canCode}
				<Alert.Root>
					<Alert.Description>{m.tpl_no_texts()}</Alert.Description>
				</Alert.Root>
			{/if}
			{#if notice}
				<Card.Root>
					<Card.Header>
						<Card.Title><h2>{m.tpl_placeholders()}</h2></Card.Title>
						<Card.Description>{notice.description}</Card.Description>
					</Card.Header>
					<Card.Content>
						<dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1.5 text-sm">
							{#each notice.placeholders as ph (ph.name)}
								<dt><code class="text-xs">{`{{ ${ph.name} }}`}</code></dt>
								<dd class="text-muted-foreground">{ph.description}</dd>
							{/each}
						</dl>
					</Card.Content>
				</Card.Root>
			{/if}
			{#if withFields}
				<Card.Root>
					<Card.Header>
						<Card.Title><h2>{m.tpl_fields()}</h2></Card.Title>
						<Card.Description>{m.tpl_fields_hint()}</Card.Description>
					</Card.Header>
					<Card.Content>
						<FieldsEditor bind:fields={fieldList} />
					</Card.Content>
					{#if !found.length && !canCode}
						<Card.Footer>
							<Button onclick={publishTexts} disabled={pending || !fieldsChanged}>
								{m.tpl_publish_texts({ version: latest + 1 })}
							</Button>
						</Card.Footer>
					{/if}
				</Card.Root>
			{/if}
			{#if canCode}
				<Card.Root>
					<Card.Content>
						<Field.FieldGroup>
							<div class="grid gap-4 sm:grid-cols-2">
								<Field.Field>
									<Field.FieldLabel for="tpl-name">{m.tpl_name()}</Field.FieldLabel>
									<Input id="tpl-name" bind:value={name} />
								</Field.Field>
								<Field.Field class="sm:order-last sm:col-span-2">
									<Field.FieldLabel for="tpl-description"
										>{m.tpl_description_label()}</Field.FieldLabel
									>
									<Textarea
										id="tpl-description"
										rows={2}
										maxlength={300}
										bind:value={description}
									/>
								</Field.Field>
								<Field.Field>
									<Field.FieldLabel for="tpl-parent">{m.tpl_parent()}</Field.FieldLabel>
									<Choice
										id="tpl-parent"
										items={[
											{ value: '', label: m.tpl_parent_none() },
											...layouts.map((t) => ({ value: t.code, label: t.name }))
										]}
										bind:value={parent}
									/>
									<Field.FieldDescription
										>{m.tpl_parent_hint({ token: '{{ content }}' })}</Field.FieldDescription
									>
								</Field.Field>
								{#if template.kind === 'email'}
									<Field.Field class="sm:col-span-2">
										<Field.FieldLabel for="tpl-subject">{m.tpl_subject()}</Field.FieldLabel>
										<Textarea
											id="tpl-subject"
											class="font-mono text-xs"
											rows={2}
											required
											bind:value={subject}
										/>
									</Field.Field>
								{/if}
								<Field.Field hidden={email}>
									<Field.FieldLabel for="tpl-paper">{m.tpl_paper()}</Field.FieldLabel>
									<Choice
										id="tpl-paper"
										items={[
											...(parent
												? [
														{
															value: '',
															label: m.tpl_paper_inherited({
																paper: paperLabel[inherited ?? 'a4']?.() ?? ''
															})
														}
													]
												: []),
											...Object.entries(paperLabel).map(([code, label]) => ({
												value: code,
												label: label()
											}))
										]}
										bind:value={paper}
									/>
								</Field.Field>
							</div>
							{#if template.kind === 'letter'}
								<Field.Field>
									<Field.FieldLabel for="tpl-signatures">{m.signature_rule()}</Field.FieldLabel>
									<Choice
										id="tpl-signatures"
										items={[
											{ value: '', label: m.signature_rule_none() },
											{ value: 'one', label: m.signature_rule_one() },
											{
												value: 'one_with_declaration',
												label: m.signature_rule_one_with_declaration()
											},
											{ value: 'both', label: m.signature_rule_both() }
										]}
										bind:value={signatures}
									/>
								</Field.Field>
							{/if}
							<Field.Field data-invalid={error?.detail ? true : undefined}>
								<Field.FieldLabel for="tpl-html">{m.tpl_code()}</Field.FieldLabel>
								<Textarea
									id="tpl-html"
									bind:value={html}
									rows={26}
									spellcheck={false}
									wrap="off"
									aria-invalid={error?.detail ? true : undefined}
									class="min-h-96 font-mono text-xs leading-relaxed"
								/>
								<Field.FieldDescription>
									{#if email}
										{m.tpl_email_code_hint({ token: '{{ content }}' })}
									{:else}
										{m.tpl_code_hint()} <code class="text-xs">{example}</code>
									{/if}
								</Field.FieldDescription>
							</Field.Field>
							{#if error}
								<ErrorAlert
									message={error.detail ? `${error.message} ${error.detail}` : error.message}
								/>
							{/if}
						</Field.FieldGroup>
					</Card.Content>
					<Card.Footer class="flex flex-wrap gap-2">
						<Button onclick={publish} disabled={pending}>
							{#if pending}<Spinner data-icon="inline-start" />{/if}
							{m.tpl_publish({ version: latest + 1 })}
						</Button>
						{#if !email}
							<Button variant="outline" onclick={pdf}>
								<FileDownIcon data-icon="inline-start" />
								{m.tpl_preview_pdf()}
							</Button>
						{/if}
					</Card.Footer>
				</Card.Root>
			{/if}
		</div>

		<Card.Root>
			<Card.Header>
				<Card.Title><h2>{m.tpl_preview()}</h2></Card.Title>
			</Card.Header>
			<Card.Content>
				<DocumentPreview html={preview} paper={effectivePaper} title={m.tpl_preview()} />
			</Card.Content>
		</Card.Root>
	</div>
</div>
