<script lang="ts">
	import { m } from '#lib/paraglide/messages.js';
	import BrandingCard from './branding-card.svelte';
	import ContactChannelsCard from './contact-channels-card.svelte';
	import DocumentTypesCard from './document-types-card.svelte';
	import FamilySignupCard from './family-signup-card.svelte';
	import LanguageCard from './language-card.svelte';
	import LegalEntitiesCard from './legal-entities-card.svelte';
	import ModulesCard from './modules-card.svelte';
	import OfferTypesCard from './offer-types-card.svelte';
	import RelationTypesCard from './relation-types-card.svelte';
	import RelationshipTypesCard from './relationship-types-card.svelte';
	import SeasonsCard from './seasons-card.svelte';
	import HolidaysCard from './holidays-card.svelte';
	import SpacesCard from './spaces-card.svelte';
	import TaskStatusesCard from './task-statuses-card.svelte';
	import TermsCard from './terms-card.svelte';
	import UnitsCard from './units-card.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head>
	<title>{m.nav_organization()} · {m.app_name()}</title>
</svelte:head>

<header class="flex flex-col gap-1">
	<h1 class="text-2xl leading-tight font-semibold tracking-tight">{m.nav_organization()}</h1>
	<p class="max-w-3xl text-sm text-muted-foreground">{m.org_description()}</p>
</header>

<div class="flex max-w-4xl flex-col gap-4">
	<LegalEntitiesCard structure={data.structure} />
	<BrandingCard branding={data.branding} />
	<LanguageCard language={data.language} />
	<FamilySignupCard enabled={data.site.family_signup} />
	<ModulesCard hidden={data.me.hidden_modules} />
	<UnitsCard structure={data.structure} />
	<SpacesCard spaces={data.spaces} structure={data.structure} />
	<SeasonsCard seasons={data.structure.seasons} />
	<HolidaysCard />
	<OfferTypesCard types={data.offerTypes} inherited={data.inherited} taxRules={data.taxRules} />
	<RelationshipTypesCard types={data.relationshipTypes} />
	<RelationTypesCard types={data.relationTypes} />
	{#if data.channels}<ContactChannelsCard list={data.channels} />{/if}
	{#if data.taskStatuses}<TaskStatusesCard statuses={data.taskStatuses} />{/if}
	<DocumentTypesCard types={data.documentTypes} />
	<TermsCard labels={data.terms} units={data.structure.units} />
</div>
