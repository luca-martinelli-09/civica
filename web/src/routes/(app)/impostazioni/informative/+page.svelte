<script lang="ts">
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Textarea } from '#lib/components/ui/textarea/index.js';
	import { kindName } from '#lib/notices.js';
	import KindsCard from './kinds-card.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
	const byKind = $derived(
		data.kinds
			.map(({ code }) => ({ kind: code, notices: data.notices.filter((n) => n.kind === code) }))
			.filter((g) => g.notices.length > 0)
	);

	function pick(entity: string) {
		const url = resolve('/(app)/impostazioni/informative');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(`${url}?entita=${entity}`, { reset: false });
	}

	let open = $state(false);
	let editing = $state<string | null>(null);
	let form = $state(blank());
	let error = $state<string | null>(null);

	function blank(n?: Schemas['Notice']) {
		return {
			kind: n?.kind ?? data.kinds.find((k) => !k.archived)?.code ?? 'privacy',
			version: n?.version ?? String(new Date().getFullYear()),
			locale: n?.locale ?? 'it',
			title: n?.title ?? '',
			body: n?.body ?? '',
			// vuoto: fino ai 18 anni decide il tutore
			self_consent_age: (n ? (n.self_consent_age ?? null) : 14) as number | null,
			guardian_signature_rule: n?.guardian_signature_rule ?? 'one'
		};
	}

	/** Nuova informativa, eventualmente come nuova versione di una esistente. */
	function edit(n?: Schemas['Notice'], newVersion = false) {
		editing = n && !newVersion ? n.id : null;
		form = blank(n);
		if (newVersion) form.version = '';
		open = true;
	}

	const save = () => {
		const body = {
			...form,
			legal_entity_id: data.entity,
			self_consent_age: form.self_consent_age ?? null
		} satisfies Schemas['NoticeInput'];
		return editing
			? api(`/notices/${editing}`, { method: 'PUT', body })
			: api('/notices', { method: 'POST', body });
	};

	async function publish(n: Schemas['Notice']) {
		error = null;
		try {
			await api(`/notices/${n.id}/publish`, { method: 'POST' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<svelte:head><title>{m.notices_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.notices_title()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.notices_description()}</p>
	</div>
	<Button onclick={() => edit()} disabled={!data.entity}>
		<PlusIcon data-icon="inline-start" />
		{m.notices_new()}
	</Button>
</header>

<div class="flex max-w-4xl flex-col gap-4">
	{#if data.entities.length > 1}
		<Field.Field class="sm:w-80">
			<Field.FieldLabel for="notices-entity">{m.ms_entity()}</Field.FieldLabel>
			<Choice
				id="notices-entity"
				items={data.entities.map((e) => ({ value: e.id, label: e.name }))}
				value={data.entity}
				onchange={(v) => pick(v)}
			/>
		</Field.Field>
	{/if}
	{#if error}<ErrorAlert message={error} />{/if}
	<KindsCard kinds={data.kinds} />

	{#each byKind as g (g.kind)}
		<Card.Root>
			<Card.Header>
				<Card.Title><h2>{kindName(data.kinds, g.kind)}</h2></Card.Title>
			</Card.Header>
			<Card.Content>
				<ul class="flex flex-col divide-y rounded-md border">
					{#each g.notices as n (n.id)}
						<li
							class={['flex flex-wrap items-center gap-3 px-3 py-2', n.retired_at && 'opacity-60']}
						>
							<div class="flex min-w-0 flex-1 flex-col gap-1">
								<span class="font-medium">{n.title}</span>
								<div class="flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
									<Badge variant="outline">{m.notices_version({ version: n.version })}</Badge>
									<Badge variant="outline">{n.locale}</Badge>
									{#if n.retired_at}
										<span>{m.notices_retired({ date: date(n.retired_at) })}</span>
									{:else if n.published_at}
										<Badge variant="secondary"
											>{m.notices_published({ date: date(n.published_at) })}</Badge
										>
									{:else}
										<Badge>{m.notices_draft()}</Badge>
									{/if}
								</div>
							</div>
							{#if !n.published_at}
								<Button
									variant="ghost"
									size="icon"
									aria-label={m.notices_edit({ title: n.title })}
									onclick={() => edit(n)}
								>
									<PencilIcon />
								</Button>
								<Button size="sm" onclick={() => publish(n)}>{m.notices_publish()}</Button>
							{:else if !n.retired_at && !data.kinds.find((k) => k.code === n.kind)?.archived}
								<Button size="sm" variant="outline" onclick={() => edit(n, true)}>
									{m.notices_new_version()}
								</Button>
							{/if}
						</li>
					{/each}
				</ul>
			</Card.Content>
		</Card.Root>
	{:else}
		<Empty.Root>
			<Empty.Header>
				<Empty.Title>{m.notices_empty()}</Empty.Title>
			</Empty.Header>
		</Empty.Root>
	{/each}
</div>

<FormDialog bind:open title={editing ? form.title : m.notices_new()} onsubmit={save}>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="notice-kind">{m.cards_kind()}</Field.FieldLabel>
				<Choice
					id="notice-kind"
					items={data.kinds
						.filter((k) => !k.archived || k.code === form.kind)
						.map((k) => ({ value: k.code, label: kindName(data.kinds, k.code) }))}
					bind:value={form.kind}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="notice-version">{m.notices_version_label()}</Field.FieldLabel>
				<Input id="notice-version" required bind:value={form.version} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="notice-locale">{m.notices_locale()}</Field.FieldLabel>
				<Input id="notice-locale" required bind:value={form.locale} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="notice-title">{m.notices_title_label()}</Field.FieldLabel>
			<Input id="notice-title" required bind:value={form.title} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="notice-body">{m.notices_body()}</Field.FieldLabel>
			<Textarea id="notice-body" required rows={8} bind:value={form.body} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="notice-age">{m.notices_self_age()}</Field.FieldLabel>
				<Input id="notice-age" type="number" min="0" max="18" bind:value={form.self_consent_age} />
				<Field.FieldDescription>{m.notices_self_age_hint()}</Field.FieldDescription>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="notice-rule">{m.signature_rule()}</Field.FieldLabel>
				<Choice
					id="notice-rule"
					items={[
						{ value: 'one', label: m.signature_rule_one() },
						{ value: 'one_with_declaration', label: m.signature_rule_one_with_declaration() },
						{ value: 'both', label: m.signature_rule_both() }
					]}
					bind:value={form.guardian_signature_rule}
				/>
			</Field.Field>
		</div>
	</Field.FieldGroup>
</FormDialog>
